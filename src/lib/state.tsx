/** 应用中枢：设置/会话/歌曲/播放状态 + 全部 action，页面经 useAppState() 消费。
 *
 * 数据流（dev.md §5.3）：
 * - 引导：readSetting → （有凭据）ampache_handshake + ampache_songs；
 * - 播放状态：player://state 事件 ~4Hz 增量更新（command 返回值用于即时反馈）；
 * - player://ended → 按播放顺序（含随机）自动下一首；
 * - 播放顺序：order（索引排列）+ pos（当前位置），随机模式 Fisher–Yates 洗牌。
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react"

import { useToast } from "@/components/ui/toast"

import * as api from "./tauri"
import { useI18n } from "./i18n"
import { readSetting, writeSetting } from "./settings"
import { defaultSettings } from "./settings-merge"
import { shuffleIndices } from "./shuffle"
import type {
  AppSettings,
  PlayerStateSnapshot,
  SessionInfo,
  Song,
} from "./types"

interface OrderState {
  order: number[]
  pos: number
}

interface AppStateValue {
  settings: AppSettings | null
  songs: Song[]
  session: SessionInfo | null
  current: Song | null
  state: PlayerStateSnapshot | null
  error: string | null
  booted: boolean
  connecting: boolean
  connect: (s: AppSettings) => Promise<void>
  refreshSongs: () => Promise<void>
  playSong: (song: Song) => Promise<void>
  toggle: () => Promise<void>
  seek: (seconds: number) => Promise<void>
  setVolume: (v: number) => Promise<void>
  setMuted: (on: boolean) => Promise<void>
  next: () => Promise<void>
  prev: () => Promise<void>
  /** 播放页随机开关：持久化到设置并重建播放顺序（当前曲保持播放）。 */
  toggleRandomizer: () => Promise<void>
  /** 循环全部（默认开）：播完最后一首回第一首。 */
  repeatAll: boolean
  toggleRepeatAll: () => Promise<void>
  clearError: () => void
  /** 播放顺序内上一首/下一首是否可用（对齐旧版 canLast/canNext 语义）。 */
  canPrev: boolean
  canNext: boolean
}

const AppStateContext = createContext<AppStateValue | null>(null)

function identityOrder(n: number): number[] {
  return Array.from({ length: n }, (_, i) => i)
}

function errMsg(e: unknown): string {
  return e instanceof Error ? e.message : String(e)
}

export function AppStateProvider({ children }: { children: ReactNode }) {
  const { setLang, t } = useI18n()
  const { notify } = useToast()
  const [settings, setSettings] = useState<AppSettings | null>(null)
  const [songs, setSongs] = useState<Song[]>([])
  const [session, setSession] = useState<SessionInfo | null>(null)
  const [current, setCurrent] = useState<Song | null>(null)
  const [state, setState] = useState<PlayerStateSnapshot | null>(null)
  const [error, setError] = useState<string | null>(null)
  const [booted, setBooted] = useState(false)
  const [connecting, setConnecting] = useState(false)
  const [repeatAll, setRepeatAll] = useState(defaultSettings.repeatAll)
  const [orderState, setOrderState] = useState<OrderState>({
    order: [],
    pos: -1,
  })

  // 事件回调用的最新值镜像（避免 stale closure；useEffect 同步，避免渲染期副作用）
  const songsRef = useRef<Song[]>([])
  const orderRef = useRef<OrderState>({ order: [], pos: -1 })
  const randomizerRef = useRef(false)
  // 播放失败处理器的引用：loadAndSet 的 catch 经它调用，打破 loadAndSet ↔ advance 的循环依赖
  const failureRef = useRef<(msg: string) => void>(() => {})
  // seek 序号：只采纳最新一次 seek 的响应，避免被取代的旧 seek 快照覆盖
  const seekSeqRef = useRef(0)
  const settingsRef = useRef<AppSettings | null>(null)
  const repeatAllRef = useRef(defaultSettings.repeatAll)
  const volumePersistTimer = useRef<number | undefined>(undefined)
  const currentRef = useRef<Song | null>(null)
  const stateRef = useRef<PlayerStateSnapshot | null>(null)
  useEffect(() => {
    songsRef.current = songs
  }, [songs])
  useEffect(() => {
    currentRef.current = current
  }, [current])
  useEffect(() => {
    stateRef.current = state
  }, [state])
  useEffect(() => {
    settingsRef.current = settings
  }, [settings])
  useEffect(() => {
    repeatAllRef.current = repeatAll
  }, [repeatAll])
  useEffect(() => {
    orderRef.current = orderState
  }, [orderState])
  useEffect(() => {
    randomizerRef.current = settings?.randomizer ?? false
  }, [settings])

  /** handshake + 拉歌 + 重建播放顺序；失败 throw（调用方 catch）。 */
  const doConnect = useCallback(async (s: AppSettings) => {
    setConnecting(true)
    setError(null)
    try {
      const secret =
        s.ampacheAuthType === "User / ApiKey" ? s.ampacheApiKey : s.ampachePassword
      const info = await api.ampacheHandshake(
        s.ampacheURL,
        s.ampacheAuthType,
        s.ampacheUsername,
        secret
      )
      setSession(info)
      const list = await api.ampacheSongs()
      setSongs(list)
      songsRef.current = list
      const order = s.randomizer
        ? shuffleIndices(list.length)
        : identityOrder(list.length)
      const next = { order, pos: -1 }
      setOrderState(next)
      orderRef.current = next
    } finally {
      setConnecting(false)
    }
  }, [])

  // 引导：读设置 →（有凭据）连接。StrictMode 双挂载守卫。
  const bootedRef = useRef(false)
  useEffect(() => {
    if (bootedRef.current) return
    bootedRef.current = true
    void (async () => {
      try {
        const s = await readSetting()
        setSettings(s)
        settingsRef.current = s
        setRepeatAll(s.repeatAll)
        repeatAllRef.current = s.repeatAll
        if (typeof s.volume === "number") {
          // 收回快照写进 state：监控线程只在播放时发状态事件，
          // 若丢弃返回值，启动后音量条会兜底显示 100% 直到首次播放
          setState(await api.playerSetVolume(Math.min(1, Math.max(0, s.volume))))
        }
        if (s.language === "en" || s.language === "zh-CN") {
          setLang(s.language)
        }
        if (s.ampacheURL && s.ampacheUsername) {
          await doConnect(s)
        }
      } catch (e) {
        setError(errMsg(e))
      } finally {
        setBooted(true)
      }
    })()
  }, [doConnect, setLang])

  /** 把当前曲 + 播放模式推送给 Rust 侧 MPRIS 服务端（桌面环境展示）。 */
  const pushMprisMeta = useCallback(() => {
    const song = currentRef.current
    void api.playerSetPlaybackMeta({
      id: song?.id ?? null,
      title: song ? song.title || song.name : null,
      artist: song?.artist?.name ?? null,
      album: song?.album?.name ?? null,
      art: song?.art ?? null,
      lengthSecs: song?.time ?? null,
      repeatAll: repeatAllRef.current,
      shuffle: randomizerRef.current,
    })
  }, [])

  /** 载入并播放指定歌曲，同步顺序状态。 */
  const loadAndSet = useCallback(
    async (song: Song, pos: number, order: number[]) => {
      const next = { order, pos }
      setOrderState(next)
      orderRef.current = next
      setCurrent(song)
      currentRef.current = song
      pushMprisMeta()
      try {
        await api.playerLoad(song.url, song.id, song.time ?? null)
        setError(null)
      } catch (e) {
        // 播放失败（如不可解码格式）：右上角警告 + 自动跳下一首（见 handlePlaybackFailure）
        failureRef.current(errMsg(e))
      }
    },
    [pushMprisMeta]
  )

  const playSong = useCallback(
    async (song: Song) => {
      const list = songsRef.current
      const cur = orderRef.current
      const idx = list.findIndex((s) => s.id === song.id)
      if (idx < 0) return
      let { order } = cur
      let pos = order.indexOf(idx)
      if (pos < 0) {
        // 歌曲不在当前顺序里：重建（随机模式把这首排第一）
        order = randomizerRef.current
          ? [idx, ...shuffleIndices(list.length).filter((i) => i !== idx)]
          : identityOrder(list.length)
        pos = 0
      }
      await loadAndSet(song, pos, order)
    },
    [loadAndSet]
  )

  /** 顺序内前进/后退。循环全部开启时越界 wrap；wrap=false 时越界静默忽略
   *  （播放失败自动跳用它，避免整表不可播时死循环）。 */
  const advance = useCallback(
    async (delta: 1 | -1, wrap = true) => {
      const list = songsRef.current
      const { order, pos } = orderRef.current
      if (order.length === 0 || pos < 0) return
      let nextPos = pos + delta
      if (nextPos < 0 || nextPos >= order.length) {
        if (!wrap || !repeatAllRef.current) return
        nextPos = delta === 1 ? 0 : order.length - 1
      }
      const song = list[order[nextPos]]
      if (!song) return
      await loadAndSet(song, nextPos, order)
    },
    [loadAndSet]
  )

  /** 播放失败统一处理：右上角弹警告 + 自动播下一首。
   *  loadAndSet 的 catch 经 failureRef 调用，避免与 advance 的循环依赖；
   *  级联由播放列表边界自然收敛（advance 越界即返回）。 */
  const handlePlaybackFailure = useCallback(
    (msg: string) => {
      notify({
        title: t("player.playbackFailed"),
        description: msg,
        kind: "error",
      })
      void advance(1, false)
    },
    [notify, t, advance]
  )
  useEffect(() => {
    failureRef.current = handlePlaybackFailure
  }, [handlePlaybackFailure])

  // 事件订阅：state ~4Hz / ended → 自动下一首 / error
  useEffect(() => {
    let disposed = false
    const cleanups: Array<() => void> = []
    const track = (p: Promise<() => void>) => {
      void p.then((un) => {
        if (disposed) un()
        else cleanups.push(un)
      })
    }
    track(
      api.onPlayerState((e) => {
        if (disposed) return
        setState((prev) => ({
          id: e.id,
          playing: e.playing,
          position: e.position,
          duration: e.duration,
          volume: e.volume,
          muted: prev?.muted ?? false,
        }))
      })
    )
    track(
      api.onPlayerEnded(() => {
        if (!disposed) void advance(1)
      })
    )
    track(
      api.onPlayerError((msg) => {
        if (!disposed) failureRef.current(msg)
      })
    )
    return () => {
      disposed = true
      cleanups.forEach((fn) => fn())
    }
  }, [advance])

  const toggle = useCallback(async () => {
    try {
      const playing = await api.playerToggle()
      setState((prev) => (prev ? { ...prev, playing } : prev))
      setError(null)
    } catch (e) {
      setError(errMsg(e))
    }
  }, [])

  const seek = useCallback(async (seconds: number) => {
    // 乐观更新：重载期间监控线程不发状态事件，若立即回退到旧 position
    // 就会「先还原再跳」。先把目标位置写进 state，加载完再由权威快照纠正。
    const mySeq = ++seekSeqRef.current
    let prevPosition: number | null = null
    setState((prev) => {
      prevPosition = prev?.position ?? null
      return prev ? { ...prev, position: seconds } : prev
    })
    try {
      const snap = await api.playerSeek(seconds)
      // 只采纳最新一次 seek 的响应：被取代的旧 seek 返回的旧快照不许覆盖
      if (mySeq === seekSeqRef.current) {
        setState(snap)
        setError(null)
      }
    } catch (e) {
      if (mySeq === seekSeqRef.current) {
        setState((prev) =>
          prev
            ? {
                ...prev,
                position: prevPosition ?? prev.position,
                playing: false,
              }
            : prev
        )
        setError(errMsg(e))
      }
    }
  }, [])

  const setVolume = useCallback(async (v: number) => {
    try {
      setState(await api.playerSetVolume(v))
      setError(null)
      // 持久化上次音量：拖动时防抖，避免每次 onChange 落盘
      window.clearTimeout(volumePersistTimer.current)
      volumePersistTimer.current = window.setTimeout(() => {
        const s = settingsRef.current
        if (s) void writeSetting({ ...s, volume: v }).catch(() => {})
      }, 300)
    } catch (e) {
      setError(errMsg(e))
    }
  }, [])

  const setMuted = useCallback(async (on: boolean) => {
    try {
      setState(await api.playerMute(on))
      setError(null)
    } catch (e) {
      setError(errMsg(e))
    }
  }, [])

  const next = useCallback(() => advance(1), [advance])
  // 上一首：播放超过 3 秒时先重播当前曲（桌面播放器通用行为），否则上一首。
  const prev = useCallback(async () => {
    if ((stateRef.current?.position ?? 0) > 3) {
      await seek(0)
    } else {
      await advance(-1)
    }
  }, [seek, advance])

  /** 切换随机播放：写回设置文件，并围绕当前曲重建播放顺序（不打断播放）。
   * 随机时当前曲排首、其余洗牌；顺序时按自然序号定位当前曲。 */
  const toggleRandomizer = useCallback(async () => {
    if (!settings) return
    const on = !settings.randomizer
    const nextSettings = { ...settings, randomizer: on }
    try {
      await writeSetting(nextSettings)
    } catch (e) {
      setError(errMsg(e))
      return
    }
    setSettings(nextSettings)
    randomizerRef.current = on
    pushMprisMeta()
    const list = songsRef.current
    if (list.length === 0) return
    const curIdx = current ? list.findIndex((s) => s.id === current.id) : -1
    const order =
      curIdx < 0
        ? on
          ? shuffleIndices(list.length)
          : identityOrder(list.length)
        : on
          ? [curIdx, ...shuffleIndices(list.length).filter((i) => i !== curIdx)]
          : identityOrder(list.length)
    const nextOrder = {
      order,
      pos: curIdx < 0 ? -1 : order.indexOf(curIdx),
    }
    setOrderState(nextOrder)
    orderRef.current = nextOrder
  }, [settings, current, pushMprisMeta])

  /** 设置页保存后调用：更新 settings + 重连（失败 throw）。 */
  const connect = useCallback(
    async (s: AppSettings) => {
      setSettings(s)
      await doConnect(s)
    },
    [doConnect]
  )

  /** 重新拉取歌曲列表并重建顺序；当前曲仍在新列表中时保留其位置。
   * ampacheSongs 失败（如会话过期 SessionExpired）时，用当前设置重握手一次再重试一次，
   * 仍失败才把错误抛给调用方。 */
  const refreshSongs = useCallback(async () => {
    let list: Song[]
    try {
      list = await api.ampacheSongs()
    } catch (e) {
      const s = settingsRef.current
      if (!s) throw e
      const secret =
        s.ampacheAuthType === "User / ApiKey" ? s.ampacheApiKey : s.ampachePassword
      const info = await api.ampacheHandshake(
        s.ampacheURL,
        s.ampacheAuthType,
        s.ampacheUsername,
        secret
      )
      setSession(info)
      list = await api.ampacheSongs()
    }
    setSongs(list)
    songsRef.current = list
    const order = randomizerRef.current
      ? shuffleIndices(list.length)
      : identityOrder(list.length)
    const cur = currentRef.current
    const curIdx = cur ? list.findIndex((s) => s.id === cur.id) : -1
    const nextOrder = { order, pos: curIdx < 0 ? -1 : order.indexOf(curIdx) }
    setOrderState(nextOrder)
    orderRef.current = nextOrder
  }, [])

  const clearError = useCallback(() => setError(null), [])

  /** 切换循环全部：先持久化回设置，失败则中止（与 toggleRandomizer 一致）。 */
  const toggleRepeatAll = useCallback(async () => {
    if (!settings) return
    const next = !settings.repeatAll
    const nextSettings = { ...settings, repeatAll: next }
    try {
      await writeSetting(nextSettings)
    } catch (e) {
      setError(errMsg(e))
      return
    }
    setSettings(nextSettings)
    repeatAllRef.current = next
    setRepeatAll(next)
    pushMprisMeta()
  }, [settings, pushMprisMeta])

  // MPRIS 反向事件：桌面环境媒体键（D-Bus）经 Rust 转发到这里，
  // 队列逻辑仍由前端 state 执行（与按钮/键盘快捷键同一路径）。
  useEffect(() => {
    let disposed = false
    const cleanups: Array<() => void> = []
    const track = (p: Promise<() => void>) => {
      void p.then((un) => {
        if (disposed) un()
        else cleanups.push(un)
      })
    }
    track(
      api.onMprisAction((action) => {
        if (disposed) return
        switch (action) {
          case "play":
            if (!stateRef.current?.playing) void toggle()
            break
          case "pause":
          case "stop":
            if (stateRef.current?.playing) void toggle()
            break
          case "playpause":
            void toggle()
            break
          case "next":
            void next()
            break
          case "previous":
            void prev()
            break
          default:
            break
        }
      })
    )
    track(
      api.onMprisSeek((seconds) => {
        if (!disposed) void seek(seconds)
      })
    )
    track(
      api.onMprisSetShuffle((on) => {
        if (!disposed && on !== randomizerRef.current) void toggleRandomizer()
      })
    )
    track(
      api.onMprisSetLoop((status) => {
        if (!disposed && (status === "Playlist") !== repeatAllRef.current) {
          void toggleRepeatAll()
        }
      })
    )
    track(
      api.onMprisVolume((volume) => {
        if (!disposed) void setVolume(volume)
      })
    )
    return () => {
      disposed = true
      cleanups.forEach((fn) => fn())
    }
  }, [toggle, next, prev, seek, setVolume, toggleRandomizer, toggleRepeatAll])

  // 顺序内上一首/下一首可用性（循环全部时只要有顺序即可 wrap）
  const hasOrder = orderState.order.length > 0 && orderState.pos >= 0
  const canPrev = repeatAll ? hasOrder : orderState.pos > 0
  const canNext = repeatAll
    ? hasOrder
    : orderState.pos >= 0 && orderState.pos < orderState.order.length - 1

  const value: AppStateValue = {
    settings,
    songs,
    session,
    current,
    state,
    error,
    booted,
    connecting,
    connect,
    refreshSongs,
    playSong,
    toggle,
    seek,
    setVolume,
    setMuted,
    next,
    prev,
    toggleRandomizer,
    repeatAll,
    toggleRepeatAll,
    clearError,
    canPrev,
    canNext,
  }

  return (
    <AppStateContext.Provider value={value}>{children}</AppStateContext.Provider>
  )
}

export function useAppState(): AppStateValue {
  const ctx = useContext(AppStateContext)
  if (!ctx) {
    throw new Error("useAppState must be used within AppStateProvider")
  }
  return ctx
}