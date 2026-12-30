//! Ampache 6.x JSON API 客户端（M2）。
//!
//! 凭据与会话留在 Rust：握手成功后仅保存 `url + auth token + 统计`，
//! 密码/apikey 本身不落任何持久层；前端只拿结果（会话统计、歌曲列表）。
//!
//! handshake 密码模式：`key = sha256(password)`、`passphrase = sha256(timestamp + key)`（hex）；
//! apikey 模式：`key = sha256(apikey)`、`passphrase = sha256(user + key)`。
//! 请求一律 `GET {base}/server/json.server.php?action=<action>&...`；
//! 错误信封 `{"error":{errorCode,errorMessage,...}}` 统一检查（直接取字段，不整体 clone）。

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use parking_lot::Mutex;
use reqwest::Client;
use serde::de::DeserializeOwned;
use sha2::{Digest, Sha256};

use crate::ampache::error::{AmpacheError, Result};
use crate::ampache::types::{PingInfo, SessionInfo, Song, SongsResponse};

/// 会话状态：握手成功后仅存 url + auth token + 统计（凭据不存）。
#[derive(Debug, Clone, Default)]
pub struct Session {
    pub url: String,
    pub auth: String,
    pub info: SessionInfo,
    /// `session_expire` 解析后的过期时刻；无法解析时为 `None`（不做过期拦截）。
    pub expires_at: Option<SystemTime>,
}

impl Session {
    /// 会话是否已过期（无过期信息时视为未过期）。
    pub fn is_expired(&self) -> bool {
        self.expires_at.is_some_and(|t| SystemTime::now() >= t)
    }
}

/// Ampache 客户端：可复用 `reqwest::Client` + 会话状态（tauri managed；Clone 廉价）。
#[derive(Clone)]
pub struct AmpacheClient {
    http: Client,
    session: Arc<Mutex<Option<Session>>>,
}

impl Default for AmpacheClient {
    fn default() -> Self {
        Self {
            // JSON API 请求一律短时：连接 10s、整体 30s（覆盖响应体读取）。
            // 构建失败时退回无超时默认 Client，避免 Default 惊慌。
            http: Client::builder()
                .connect_timeout(Duration::from_secs(10))
                .timeout(Duration::from_secs(30))
                .build()
                .unwrap_or_default(),
            session: Arc::new(Mutex::new(None)),
        }
    }
}

impl AmpacheClient {
    /// 当前会话；未握手报错，会话过期时清除本地会话并报 `SessionExpired`。
    pub fn session(&self) -> Result<Session> {
        let mut guard = self.session.lock();
        let Some(session) = guard.clone() else {
            return Err(AmpacheError::NoSession);
        };
        if session.is_expired() {
            *guard = None;
            return Err(AmpacheError::SessionExpired);
        }
        Ok(session)
    }

    /// 会话快照（未握手为 `None`），供 UI 展示。
    pub fn session_info(&self) -> Option<Session> {
        self.session.lock().clone()
    }

    /// 清除会话（登出/换服务器后）。
    pub fn clear_session(&self) {
        *self.session.lock() = None;
    }

    /// ping：server/version/compatible。未握手时必须显式给 `url`；有会话则顺带携带 auth。
    ///
    /// auth 只带给**同一服务器**：显式覆盖了别的 `url` 时绝不把旧会话的
    /// token 串到新服务器（防 token 泄露）。
    pub async fn ping(&self, url: Option<&str>, version: Option<&str>) -> Result<PingInfo> {
        let explicit = matches!(url, Some(u) if !u.is_empty());
        let base = match url {
            Some(u) if !u.is_empty() => u.to_string(),
            _ => self.session()?.url,
        };
        let auth = self
            .session_info()
            .filter(|s| !explicit || s.url.trim_end_matches('/') == base.trim_end_matches('/'))
            .map(|s| s.auth);
        let params: Vec<(&str, Option<&str>)> =
            vec![("auth", auth.as_deref()), ("version", version)];
        self.request(&base, "ping", &params).await
    }

    /// handshake（密码模式）：计算 passphrase 并建立会话。
    pub async fn handshake_password(
        &self,
        url: &str,
        username: &str,
        password: &str,
        version: Option<&str>,
    ) -> Result<SessionInfo> {
        let timestamp = unix_timestamp();
        let key = sha256_hex(password);
        let passphrase = sha256_hex(&format!("{timestamp}{key}"));
        let params: Vec<(&str, Option<&str>)> = vec![
            ("auth", Some(passphrase.as_str())),
            ("timestamp", Some(timestamp.as_str())),
            ("user", Some(username)),
            ("version", version),
        ];
        self.establish(url, &params).await
    }

    /// handshake（apikey 模式）。
    pub async fn handshake_apikey(
        &self,
        url: &str,
        username: &str,
        apikey: &str,
        version: Option<&str>,
    ) -> Result<SessionInfo> {
        let key = sha256_hex(apikey);
        let passphrase = sha256_hex(&format!("{username}{key}"));
        let params: Vec<(&str, Option<&str>)> =
            vec![("auth", Some(passphrase.as_str())), ("version", version)];
        self.establish(url, &params).await
    }

    /// songs：拉取歌曲列表（需会话）。兼容 `{"song":[...]}` 与裸数组两种响应形态。
    pub async fn songs(
        &self,
        filter: Option<&str>,
        offset: Option<u32>,
        limit: Option<u32>,
    ) -> Result<Vec<Song>> {
        let session = self.session()?;
        let offset_s = offset.map(|v| v.to_string());
        let limit_s = limit.map(|v| v.to_string());
        let params: Vec<(&str, Option<&str>)> = vec![
            ("auth", Some(session.auth.as_str())),
            ("filter", filter),
            ("offset", offset_s.as_deref()),
            ("limit", limit_s.as_deref()),
        ];
        let resp: SongsResponse = self.request(&session.url, "songs", &params).await?;
        Ok(resp.into_vec())
    }

    /// goodbye：通知服务器结束会话并清除本地会话。
    ///
    /// 注意：旧前端 `v6.ts` 的 goodbye 误调了 handshake（既有 bug），此处为正确实现。
    /// 通知请求失败（网络/服务端）也不阻断本地清理——本地会话是权威状态，
    /// 残留会话只会让后续请求拿着失效 token 继续打。
    pub async fn goodbye(&self) -> Result<()> {
        let session = self.session()?;
        let params: Vec<(&str, Option<&str>)> = vec![("auth", Some(session.auth.as_str()))];
        let _ = self.raw_request(&session.url, "goodbye", &params).await;
        self.clear_session();
        Ok(())
    }

    /// handshake 公共收尾：解析结果，成功则保存会话（凭据不存）。
    async fn establish(&self, url: &str, params: &[(&str, Option<&str>)]) -> Result<SessionInfo> {
        let info: SessionInfo = self.request(url, "handshake", params).await?;
        let session = Session {
            url: url.to_string(),
            auth: info.auth.clone(),
            info: info.clone(),
            expires_at: info.session_expire.as_deref().and_then(parse_rfc3339),
        };
        *self.session.lock() = Some(session);
        Ok(info)
    }

    /// `类型化请求：raw_request` + 反序列化。
    async fn request<T: DeserializeOwned>(
        &self,
        base: &str,
        action: &str,
        params: &[(&str, Option<&str>)],
    ) -> Result<T> {
        let value = self.raw_request(base, action, params).await?;
        serde_json::from_value(value).map_err(AmpacheError::Json)
    }

    /// 底层请求：组 query → GET → 状态码检查 → JSON 解析 → 错误信封检查。
    async fn raw_request(
        &self,
        base: &str,
        action: &str,
        params: &[(&str, Option<&str>)],
    ) -> Result<serde_json::Value> {
        // Serializer 非 Send：块作用域确保它在 await 前 drop，
        // 否则局部变量横跨 await 会让 command future 非 Send（m07）
        let url = {
            let mut qs = url::form_urlencoded::Serializer::new(String::new());
            qs.append_pair("action", action);
            for (k, v) in params {
                if let Some(v) = v {
                    qs.append_pair(k, v);
                }
            }
            format!(
                "{}/server/json.server.php?{}",
                base.trim_end_matches('/'),
                qs.finish()
            )
        };

        let resp = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(AmpacheError::Http)?;
        let status = resp.status();
        if !status.is_success() {
            return Err(AmpacheError::Status(status.as_u16()));
        }
        // reqwest 的 json() 把读取与解析失败都包成 reqwest::Error（is_decode 可辨）
        let value: serde_json::Value = resp.json().await.map_err(AmpacheError::Http)?;

        // 错误信封：{"error":{"errorCode","errorMessage",...}}——直接取字段
        if let Some(err) = value.get("error").and_then(|e| e.as_object()) {
            let code = err
                .get("errorCode")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            let message = err
                .get("errorMessage")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            return Err(AmpacheError::Api {
                code: code.to_string(),
                message: message.to_string(),
            });
        }
        Ok(value)
    }
}

/// 解析 RFC 3339 时间戳（`YYYY-MM-DDTHH:MM:SS[.frac](Z|±HH:MM)`）为 `SystemTime`。
///
/// Ampache 的 `session_expire` 用此格式；只支持完整日期时间 + 时区偏移，
/// 其它形态返回 `None`（调用方按「无过期信息」处理，不拦截）。
fn parse_rfc3339(s: &str) -> Option<SystemTime> {
    let bytes = s.as_bytes();
    if bytes.len() < 20 || bytes[4] != b'-' || bytes[7] != b'-' || bytes[10] != b'T' {
        return None;
    }
    let num = |from: usize, to: usize| -> Option<i64> { s.get(from..to)?.parse().ok() };
    let (year, month, day) = (num(0, 4)?, num(5, 7)?, num(8, 10)?);
    let (hour, min, sec) = (num(11, 13)?, num(14, 16)?, num(17, 19)?);
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) || hour > 23 || min > 59 || sec > 60 {
        return None;
    }
    // 小数秒：跳过 `.` 后连续数字，秒精度足够（过期判定不需要亚秒）
    let mut rest = &s[19..];
    if let Some(frac) = rest.strip_prefix('.') {
        let digits = frac.bytes().take_while(u8::is_ascii_digit).count();
        rest = &frac[digits..];
    }
    // 时区偏移 → 秒（东正西负，UTC 换算时减去）
    let offset_secs: i64 = match rest {
        "Z" => 0,
        _ if rest.len() == 6
            && (rest.starts_with('+') || rest.starts_with('-'))
            && rest.as_bytes()[3] == b':' =>
        {
            let sign = if rest.starts_with('-') { -1 } else { 1 };
            let oh: i64 = rest[1..3].parse().ok()?;
            let om: i64 = rest[4..6].parse().ok()?;
            sign * (oh * 3600 + om * 60)
        }
        _ => return None,
    };
    let days = days_from_civil(year, month, day);
    let epoch_secs = days * 86_400 + hour * 3600 + min * 60 + sec - offset_secs;
    UNIX_EPOCH.checked_add(Duration::from_secs(u64::try_from(epoch_secs).unwrap_or(0)))
}

/// Hinnant days-from-civil：`y-m-d` 距 1970-01-01 的天数（proleptic Gregorian）。
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y_adj = if m <= 2 { y - 1 } else { y };
    let era = if y_adj >= 0 { y_adj } else { y_adj - 399 } / 400;
    let yoe = y_adj - era * 400;
    let mp = if m > 2 { m - 3 } else { m + 9 };
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// SHA-256 → 小写 hex（ampache passphrase 计算用）。
fn sha256_hex(input: &str) -> String {
    use std::fmt::Write as _;
    let mut hasher = Sha256::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in &digest {
        // 写入 String 恒成功
        let _ = write!(out, "{byte:02x}");
    }
    out
}

/// Unix 时间戳（秒，十进制字符串）。
fn unix_timestamp() -> String {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs().to_string())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read as _, Write as _};
    use std::net::TcpListener;
    use std::thread;

    // SHA-256 标准测试向量（FIPS 180-4）
    const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const ABC_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    const HANDSHAKE_BODY: &str = r#"{"auth":"MOCKTOKEN123","api":"6.3.0","session_expire":"2099-12-31T23:59:59+00:00","songs":42,"albums":9,"artists":17}"#;
    const SONGS_BODY: &str = r#"{"song":[{"id":"2514","title":"龙卷风","name":"龙卷风","artist":{"id":"3045","name":"周杰伦"},"album":{"id":"1790","name":"Jay 同名专辑"},"url":"http://example.invalid/dl?id=2514","time":251,"year":2000,"track":9,"format":"wav","mime":"audio/wav","bitrate":1536000,"art":"http://example.invalid/art?1"}],"total_count":1}"#;
    const ERROR_BODY: &str = r#"{"error":{"errorAction":"handshake","errorCode":"100","errorMessage":"Login name or password is incorrect","errorType":"access"}}"#;

    #[test]
    fn sha256_hex_known_vectors() {
        assert_eq!(sha256_hex(""), EMPTY_SHA256);
        assert_eq!(sha256_hex("abc"), ABC_SHA256);
    }

    #[test]
    fn songs_response_parses_both_shapes() {
        let wrapped: SongsResponse =
            serde_json::from_str(r#"{"song":[{"id":"1","title":"t","url":"u"}],"total_count":1}"#)
                .unwrap();
        assert_eq!(wrapped.into_vec().len(), 1);
        let bare: SongsResponse =
            serde_json::from_str(r#"[{"id":"2","title":"t2","url":"u2"}]"#).unwrap();
        assert_eq!(bare.into_vec().len(), 1);
    }

    /// 最小 HTTP mock 服务器：按请求行中的子串路由响应体。
    fn spawn_mock(routes: Vec<(&'static str, String)>) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let mut buf = [0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let body = routes
                    .iter()
                    .find_map(|(k, b)| req.contains(k).then_some(b.clone()))
                    .unwrap_or_else(|| ERROR_BODY.to_string());
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|()| stream.write_all(body.as_bytes()))
                    .and_then(|()| stream.flush());
            }
        });
        port
    }

    #[tokio::test]
    async fn handshake_then_songs_mock() {
        let port = spawn_mock(vec![
            ("action=handshake", HANDSHAKE_BODY.to_string()),
            ("action=songs", SONGS_BODY.to_string()),
        ]);
        let url = format!("http://127.0.0.1:{port}");
        let client = AmpacheClient::default();

        let info = client
            .handshake_password(&url, "user", "pass", None)
            .await
            .unwrap();
        assert_eq!(info.auth, "MOCKTOKEN123");
        assert_eq!(info.songs, 42);

        // 会话已保存：仅 url + auth + 统计，无凭据字段
        let session = client.session().unwrap();
        assert_eq!(session.url, url);
        assert_eq!(session.auth, "MOCKTOKEN123");

        let songs = client.songs(None, None, None).await.unwrap();
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].id, "2514");
        assert_eq!(songs[0].title, "龙卷风");
        assert_eq!(songs[0].artist.name, "周杰伦");
        assert_eq!(songs[0].album.name, "Jay 同名专辑");
        assert_eq!(songs[0].time, Some(251));
        assert_eq!(
            songs[0].art.as_deref(),
            Some("http://example.invalid/art?1")
        );
    }

    #[tokio::test]
    async fn handshake_apikey_mock() {
        let port = spawn_mock(vec![("action=handshake", HANDSHAKE_BODY.to_string())]);
        let url = format!("http://127.0.0.1:{port}");
        let client = AmpacheClient::default();
        let info = client
            .handshake_apikey(&url, "user", "myapikey", None)
            .await
            .unwrap();
        assert_eq!(info.auth, "MOCKTOKEN123");
    }

    #[tokio::test]
    async fn handshake_error_envelope() {
        let port = spawn_mock(vec![("action=handshake", ERROR_BODY.to_string())]);
        let url = format!("http://127.0.0.1:{port}");
        let client = AmpacheClient::default();
        let err = client
            .handshake_password(&url, "user", "wrong", None)
            .await
            .unwrap_err();
        match err {
            AmpacheError::Api { code, message } => {
                assert_eq!(code, "100");
                assert!(message.contains("incorrect"));
            }
            other => panic!("expected Api error, got: {other:?}"),
        }
        // 失败不保存会话
        assert!(client.session_info().is_none());
    }

    #[tokio::test]
    async fn songs_without_session_errors() {
        let client = AmpacheClient::default();
        let err = client.songs(None, None, None).await.unwrap_err();
        assert!(matches!(err, AmpacheError::NoSession));
    }

    #[test]
    fn parse_rfc3339_known_instants() {
        // 1970-01-01T00:00:00Z = epoch 0
        assert_eq!(parse_rfc3339("1970-01-01T00:00:00Z"), Some(UNIX_EPOCH));
        // 2026-12-29T00:00:00+00:00 = 1798281600（与 HANDSHAKE_BODY 对齐）
        let t = parse_rfc3339("2026-12-29T00:00:00+00:00").unwrap();
        assert_eq!(
            t.duration_since(UNIX_EPOCH).unwrap().as_secs(),
            1_798_502_400
        );
        // +08:00 偏移：本地 08:00 等于 UTC 00:00
        assert_eq!(parse_rfc3339("2026-12-29T08:00:00+08:00"), Some(t));
        // 小数秒被忽略（秒精度）
        assert_eq!(parse_rfc3339("2026-12-29T00:00:00.500Z"), Some(t));
        // 闰年 2/29 合法
        assert!(parse_rfc3339("2024-02-29T12:00:00Z").is_some());
        // 形态错误 / 无时区 → None
        assert_eq!(parse_rfc3339("2026-12-29 00:00:00"), None);
        assert_eq!(parse_rfc3339("2026-13-01T00:00:00Z"), None);
        assert_eq!(parse_rfc3339("not-a-date"), None);
    }

    #[tokio::test]
    async fn expired_session_rejected_and_cleared() {
        // session_expire 已过期的握手响应：songs 应报 SessionExpired 并清会话
        const EXPIRED_BODY: &str = r#"{"auth":"OLDTOKEN","api":"6.3.0","session_expire":"2000-01-01T00:00:00+00:00","songs":1}"#;
        let port = spawn_mock(vec![
            ("action=handshake", EXPIRED_BODY.to_string()),
            ("action=songs", SONGS_BODY.to_string()),
        ]);
        let url = format!("http://127.0.0.1:{port}");
        let client = AmpacheClient::default();
        client
            .handshake_password(&url, "user", "pass", None)
            .await
            .unwrap();
        let err = client.songs(None, None, None).await.unwrap_err();
        assert!(matches!(err, AmpacheError::SessionExpired));
        assert!(client.session_info().is_none());
    }

    #[tokio::test]
    async fn goodbye_clears_session_even_on_error() {
        // goodbye 通知返回业务错误信封时，本地会话仍应清除
        let port = spawn_mock(vec![
            ("action=handshake", HANDSHAKE_BODY.to_string()),
            ("action=goodbye", ERROR_BODY.to_string()),
        ]);
        let url = format!("http://127.0.0.1:{port}");
        let client = AmpacheClient::default();
        client
            .handshake_password(&url, "user", "pass", None)
            .await
            .unwrap();
        client.goodbye().await.unwrap();
        assert!(client.session_info().is_none());
    }

    #[tokio::test]
    async fn ping_to_other_server_does_not_leak_auth() {
        // 显式给别的服务器 ping 时，请求行不应携带旧会话 auth
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let client = AmpacheClient::default();
        // 先在「本服务器」建立会话
        let p1 = spawn_mock(vec![("action=handshake", HANDSHAKE_BODY.to_string())]);
        client
            .handshake_password(&format!("http://127.0.0.1:{p1}"), "user", "pass", None)
            .await
            .unwrap();
        let handle = thread::spawn(move || {
            let (mut stream, _peer) = listener.accept().unwrap();
            let mut buf = [0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let body = r#"{"server":"mock","version":"6.3.0","compatible":"350001"}"#;
            let head = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream
                .write_all(head.as_bytes())
                .and_then(|()| stream.write_all(body.as_bytes()))
                .and_then(|()| stream.flush());
            req
        });
        let info = client
            .ping(Some(&format!("http://127.0.0.1:{port}")), None)
            .await
            .unwrap();
        assert_eq!(info.server, "mock");
        let req = handle.join().unwrap();
        assert!(
            !req.contains("auth=MOCKTOKEN123"),
            "跨服务器 ping 不应携带旧 auth: {req}"
        );
    }
}
