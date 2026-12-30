//! Ampache 客户端错误类型（m06：thiserror 定型；command 层转 String 给前端）。

use thiserror::Error;

/// Ampache 客户端统一错误。
#[derive(Debug, Error)]
pub enum AmpacheError {
    /// 网络/传输层错误。
    #[error("网络错误: {0}")]
    Http(#[source] reqwest::Error),

    /// HTTP 状态码非 2xx。
    #[error("HTTP 状态码 {0}")]
    Status(u16),

    /// 响应不是合法 JSON。
    #[error("响应不是合法 JSON: {0}")]
    Json(#[source] serde_json::Error),

    /// Ampache 业务错误（响应信封 `error.errorCode/errorMessage`）。
    #[error("Ampache 错误 [{code}]: {message}")]
    Api { code: String, message: String },

    /// 未握手（songs/goodbye 等需要先建立会话）。
    #[error("尚未握手，请先配置服务器并登录")]
    NoSession,

    /// 会话已过期（`session_expire` 已过）：需重新握手，前端据此重连。
    #[error("会话已过期，请重新连接")]
    SessionExpired,
}

/// 客户端 Result 别名。
pub type Result<T> = std::result::Result<T, AmpacheError>;
