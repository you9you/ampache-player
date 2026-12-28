//! 播放内核错误类型。
//!
//! m06 约定：内核是「库」边界，用 thiserror 定型错误；tauri command 层统一
//! `map_err(|e| e.to_string())` 转给前端，前端拿到的是可读字符串。

use thiserror::Error;

/// 播放内核统一错误。
#[derive(Debug, Error)]
pub enum PlayerError {
    /// 无可用音频输出设备（沙箱/无头环境常见）。
    #[error("无音频输出设备: {0}")]
    NoAudioDevice(#[source] rodio::DeviceSinkError),

    /// 容器无法识别、缺少音轨或音频参数不全。
    #[error("不支持或无效的媒体格式: {0}")]
    Format(String),

    /// Symphonia 探测/解码错误。
    #[error("解码错误: {0}")]
    Symphonia(#[from] symphonia::core::errors::Error),

    /// I/O 错误（本地文件读取等）。
    #[error("IO 错误: {0}")]
    Io(#[from] std::io::Error),

    /// 曲目源已关闭（切歌/停止时的正常退出信号）。
    #[error("曲目源已关闭")]
    Closed,
}

/// 内核 Result 别名。
pub type Result<T> = std::result::Result<T, PlayerError>;
