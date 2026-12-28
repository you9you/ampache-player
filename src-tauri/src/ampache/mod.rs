//! Ampache commands：handshake / ping / songs / goodbye / 会话查询。
//!
//! 凭据只在握手时作为参数进入（Rust 内算成 passphrase），之后不再经过任何
//! JS 层；前端仅消费会话统计与歌曲列表。

pub mod client;
pub mod error;
pub mod types;

pub use client::AmpacheClient;

use tauri::State;

use types::{PingInfo, SessionInfo, Song};

/// handshake：`auth_type` 与前端枚举值一致（"User / Password" / "User / `ApiKey`"），
/// `secret` 为密码或 apikey（随 `auth_type` 而定）。
#[tauri::command]
pub async fn ampache_handshake(
    client: State<'_, AmpacheClient>,
    url: String,
    auth_type: String,
    username: String,
    secret: String,
    version: Option<String>,
) -> std::result::Result<SessionInfo, String> {
    let version = version.as_deref();
    let result = match auth_type.as_str() {
        "User / Password" => {
            client
                .handshake_password(&url, &username, &secret, version)
                .await
        }
        "User / ApiKey" => {
            client
                .handshake_apikey(&url, &username, &secret, version)
                .await
        }
        other => return Err(format!("不支持的认证类型: {other}")),
    };
    result.map_err(|e| e.to_string())
}

/// ping：服务器连通性/版本探测。`url` 缺省时用当前会话的服务器地址。
#[tauri::command]
pub async fn ampache_ping(
    client: State<'_, AmpacheClient>,
    url: Option<String>,
    version: Option<String>,
) -> std::result::Result<PingInfo, String> {
    client
        .ping(url.as_deref(), version.as_deref())
        .await
        .map_err(|e| e.to_string())
}

/// songs：拉取歌曲列表（需先握手）。
#[tauri::command]
pub async fn ampache_songs(
    client: State<'_, AmpacheClient>,
    filter: Option<String>,
    offset: Option<u32>,
    limit: Option<u32>,
) -> std::result::Result<Vec<Song>, String> {
    client
        .songs(filter.as_deref(), offset, limit)
        .await
        .map_err(|e| e.to_string())
}

/// goodbye：通知服务器结束会话并清除本地会话。
#[tauri::command]
pub async fn ampache_goodbye(client: State<'_, AmpacheClient>) -> std::result::Result<(), String> {
    client.goodbye().await.map_err(|e| e.to_string())
}

/// 会话快照（UI 展示服务器统计用）；未握手为 `None`。
#[tauri::command]
pub fn ampache_session(client: State<'_, AmpacheClient>) -> Option<SessionInfo> {
    client.session_info().map(|s| s.info)
}
