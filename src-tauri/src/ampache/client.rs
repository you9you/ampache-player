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
use std::time::{SystemTime, UNIX_EPOCH};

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
}

/// Ampache 客户端：可复用 `reqwest::Client` + 会话状态（tauri managed；Clone 廉价）。
#[derive(Clone, Default)]
pub struct AmpacheClient {
    http: Client,
    session: Arc<Mutex<Option<Session>>>,
}

impl AmpacheClient {
    /// 当前会话；未握手时报错。
    pub fn session(&self) -> Result<Session> {
        self.session.lock().clone().ok_or(AmpacheError::NoSession)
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
    pub async fn ping(&self, url: Option<&str>, version: Option<&str>) -> Result<PingInfo> {
        let base = match url {
            Some(u) if !u.is_empty() => u.to_string(),
            _ => self.session()?.url,
        };
        let auth = self.session_info().map(|s| s.auth);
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
    pub async fn goodbye(&self) -> Result<()> {
        let session = self.session()?;
        let params: Vec<(&str, Option<&str>)> = vec![("auth", Some(session.auth.as_str()))];
        let _ = self.raw_request(&session.url, "goodbye", &params).await?;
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

    const HANDSHAKE_BODY: &str = r#"{"auth":"MOCKTOKEN123","api":"6.3.0","session_expire":"2026-12-29T00:00:00+00:00","songs":42,"albums":9,"artists":17}"#;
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
                    .find(|(k, _)| req.contains(k))
                    .map(|(_, b)| b.clone())
                    .unwrap_or_else(|| ERROR_BODY.to_string());
                let head = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream
                    .write_all(head.as_bytes())
                    .and_then(|_| stream.write_all(body.as_bytes()))
                    .and_then(|_| stream.flush());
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
}
