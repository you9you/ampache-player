/** 与 Rust 侧 serde 结构一一对应（字段名即 JSON 字段名，注意 session_expire 为 snake_case）。 */

/** artist / album / albumartist 的公共形状（Rust: NamedRef）。 */
export interface NamedRef {
  id: string
  name: string
}

/** 歌曲（Rust: ampache::types::Song 的字段子集）。 */
export interface Song {
  id: string
  title: string
  name: string
  artist: NamedRef
  album: NamedRef
  albumartist?: NamedRef
  /** 播放地址（自带一次性 auth token）。 */
  url: string
  art?: string | null
  /** 时长秒数（player_load 的 duration 兜底）。 */
  time?: number | null
  track?: number | null
  year?: number | null
  format?: string | null
  mime?: string | null
  bitrate?: number | null
  size?: number | null
}

/** 握手 / 会话统计（Rust: SessionInfo）。 */
export interface SessionInfo {
  auth: string
  api: string
  session_expire?: string | null
  songs: number
  albums: number
  artists: number
}

/** ping 响应（Rust: PingInfo）。 */
export interface PingInfo {
  server: string
  version: string
  compatible: string
}

/** 播放器状态快照（Rust: player::StateSnapshot，command 返回值）。 */
export interface PlayerStateSnapshot {
  id: string | null
  playing: boolean
  /** 秒（含 seek 基线）。 */
  position: number
  duration: number | null
  volume: number
  muted: boolean
}

/** player://state 事件载荷（Rust 监控线程推送，无 muted 字段）。 */
export interface PlayerStateEvent {
  id: string
  playing: boolean
  position: number
  duration: number | null
  volume: number
}

/** 认证类型（与旧前端枚举值一致，Rust command 按字面量匹配）。 */
export type AuthType = "User / Password" | "User / ApiKey"

/** 应用设置（$APPCONFIG/data/setting.json）。 */
export interface AppSettings {
  language: string
  ampacheURL: string
  ampacheAuthType: AuthType
  ampacheUsername: string
  ampachePassword: string
  ampacheApiKey: string
  randomizer: boolean
  /** 循环全部（默认开）：播完最后一首回第一首。 */
  repeatAll: boolean
  /** 上次音量 0..1（启动时恢复；缺省 1）。 */
  volume: number
}