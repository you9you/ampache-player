//! Ampache 6.x JSON API 数据结构（镜像前端 `v6_types.ts`；serde 默认忽略未知字段）。
//!
//! 错误信封 `{"error":{"errorAction","errorCode","errorMessage","errorType"}}`
//! 不设结构体——client 里直接按字段取，避免大响应整体 clone。

use serde::{Deserialize, Serialize};

/// ping 响应（dev.md §6 实测仅 server/version/compatible；其余字段容错缺省）。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct PingInfo {
    #[serde(default)]
    pub server: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub compatible: String,
}

/// handshake / 会话统计（`SessionInfo` 取 `ResponseHandshake` 常用字段，UI 够用即可）。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct SessionInfo {
    #[serde(default)]
    pub auth: String,
    #[serde(default)]
    pub api: String,
    #[serde(default)]
    pub session_expire: Option<String>,
    #[serde(default)]
    pub songs: u32,
    #[serde(default)]
    pub albums: u32,
    #[serde(default)]
    pub artists: u32,
}

/// 命名引用（artist / album / albumartist 的公共形状）。
#[derive(Debug, Clone, Default, Deserialize, Serialize)]
pub struct NamedRef {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
}

/// 歌曲（字段子集；`time` 秒数供 `player_load` 的 duration 兜底）。
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Song {
    pub id: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub artist: NamedRef,
    #[serde(default)]
    pub album: NamedRef,
    #[serde(default)]
    pub albumartist: NamedRef,
    pub url: String,
    #[serde(default)]
    pub art: Option<String>,
    #[serde(default)]
    pub time: Option<u32>,
    #[serde(default)]
    pub track: Option<u32>,
    #[serde(default)]
    pub year: Option<u32>,
    #[serde(default)]
    pub format: Option<String>,
    #[serde(default)]
    pub mime: Option<String>,
    #[serde(default)]
    pub bitrate: Option<u32>,
    #[serde(default)]
    pub size: Option<u64>,
}

/// songs 响应：兼容 `{"song":[...]}` 与裸数组 `[...]` 两种形态（untagged）。
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum SongsResponse {
    /// 标准形态：`{"song": [...], "total_count": N}`。
    Wrapped {
        #[serde(default)]
        song: Vec<Song>,
    },
    /// 裸数组形态。
    Bare(Vec<Song>),
}

impl SongsResponse {
    /// 归一为歌曲列表。
    pub fn into_vec(self) -> Vec<Song> {
        match self {
            Self::Wrapped { song } => song,
            Self::Bare(v) => v,
        }
    }
}
