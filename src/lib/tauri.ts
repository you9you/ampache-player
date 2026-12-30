/** Tauri IPC 封装：commands（invoke）与 events（listen）集中在此，页面只碰语义化函数。 */
import { invoke } from "@tauri-apps/api/core"
import { listen, type UnlistenFn } from "@tauri-apps/api/event"

import type {
  PingInfo,
  PlayerStateEvent,
  PlayerStateSnapshot,
  SessionInfo,
  Song,
} from "./types"

// ---------------------------------------------------------------------------
// player commands（Rust: src/player/mod.rs）
// ---------------------------------------------------------------------------

export const playerLoad = (
  url: string,
  id: string,
  duration?: number | null
): Promise<PlayerStateSnapshot> =>
  invoke<PlayerStateSnapshot>("player_load", {
    url,
    id,
    duration: duration ?? null,
  })

/** 返回切换后的 playing 状态。 */
export const playerToggle = (): Promise<boolean> =>
  invoke<boolean>("player_toggle")

export const playerSeek = (seconds: number): Promise<PlayerStateSnapshot> =>
  invoke<PlayerStateSnapshot>("player_seek", { seconds })

export const playerSetVolume = (
  volume: number
): Promise<PlayerStateSnapshot> =>
  invoke<PlayerStateSnapshot>("player_set_volume", { volume })

export const playerMute = (on: boolean): Promise<PlayerStateSnapshot> =>
  invoke<PlayerStateSnapshot>("player_mute", { on })

/** MPRIS 展示元信息（Linux 桌面环境）：切歌 / 循环 / 随机模式变化时推送。 */
export interface PlaybackMetaArgs {
  id: string | null
  title: string | null
  artist: string | null
  album: string | null
  art: string | null
  lengthSecs: number | null
  repeatAll: boolean
  shuffle: boolean
}

export const playerSetPlaybackMeta = (args: PlaybackMetaArgs): Promise<void> =>
  invoke<void>("player_set_playback_meta", { ...args })

// ---------------------------------------------------------------------------
// ampache commands（Rust: src/ampache/mod.rs；凭据只在握手时经过，之后不过 JS）
// ---------------------------------------------------------------------------

export const ampacheHandshake = (
  url: string,
  authType: string,
  username: string,
  secret: string
): Promise<SessionInfo> =>
  invoke<SessionInfo>("ampache_handshake", {
    url,
    authType,
    username,
    secret,
    version: null,
  })

export const ampachePing = (
  url?: string | null
): Promise<PingInfo> =>
  invoke<PingInfo>("ampache_ping", { url: url ?? null, version: null })

export const ampacheSongs = (): Promise<Song[]> =>
  invoke<Song[]>("ampache_songs", {
    filter: null,
    offset: null,
    limit: null,
  })

// ---------------------------------------------------------------------------
// 系统钥匙串机密（密码 / ApiKey）：Rust secrets.rs，key 仅 ampachePassword /
// ampacheApiKey。secret_set 返回 true=已入串、false=钥匙串不可用（回退明文）。
// ---------------------------------------------------------------------------

export const secretSet = (key: string, value: string): Promise<boolean> =>
  invoke<boolean>("secret_set", { key, value })

export const secretGet = (key: string): Promise<string | null> =>
  invoke<string | null>("secret_get", { key })

export const secretDelete = (key: string): Promise<void> =>
  invoke<void>("secret_delete", { key })

export const secretsKeyringAvailable = (): Promise<boolean> =>
  invoke<boolean>("secrets_keyring_available")

// ---------------------------------------------------------------------------
// events（Rust 监控线程推送）
// ---------------------------------------------------------------------------

export const onPlayerState = (
  cb: (e: PlayerStateEvent) => void
): Promise<UnlistenFn> =>
  listen<PlayerStateEvent>("player://state", (ev) => cb(ev.payload))

export const onPlayerEnded = (
  cb: (id: string) => void
): Promise<UnlistenFn> =>
  listen<{ id: string }>("player://ended", (ev) => cb(ev.payload.id))

export const onPlayerError = (
  cb: (message: string) => void
): Promise<UnlistenFn> =>
  listen<{ message: string }>("player://error", (ev) =>
    cb(ev.payload.message)
  )

// ---------------------------------------------------------------------------
// MPRIS（Linux 桌面环境媒体键）反向事件：Rust 收到 D-Bus 调用后转发到前端
// ---------------------------------------------------------------------------

/** 传输动作：play / pause / playpause / next / previous / stop。 */
export const onMprisAction = (
  cb: (action: string) => void
): Promise<UnlistenFn> =>
  listen<string>("mpris://action", (ev) => cb(ev.payload))

export const onMprisSeek = (
  cb: (seconds: number) => void
): Promise<UnlistenFn> => listen<number>("mpris://seek", (ev) => cb(ev.payload))

export const onMprisSetShuffle = (
  cb: (on: boolean) => void
): Promise<UnlistenFn> =>
  listen<boolean>("mpris://set_shuffle", (ev) => cb(ev.payload))

export const onMprisSetLoop = (
  cb: (status: string) => void
): Promise<UnlistenFn> =>
  listen<string>("mpris://set_loop", (ev) => cb(ev.payload))

export const onMprisVolume = (
  cb: (volume: number) => void
): Promise<UnlistenFn> =>
  listen<number>("mpris://volume", (ev) => cb(ev.payload))