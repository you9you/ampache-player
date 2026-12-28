import { useEffect, useMemo, useRef, useState } from "react"
import { Link } from "react-router"
import {
  Pause,
  Play,
  Repeat,
  Search,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
  X,
} from "lucide-react"
import defaultCover from "@/assets/cover.webp"
import { Button } from "@/components/ui/button"
import {
  Card,
  CardAction,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Slider } from "@/components/ui/slider"
import { Skeleton } from "@/components/ui/skeleton"
import { useAppState } from "@/lib/state"
import { useI18n } from "@/lib/i18n"
import { cn } from "@/lib/utils"

function formatTime(seconds?: number | null): string {
  if (!seconds || seconds < 0) return "00:00"
  const s = Math.floor(seconds)
  const m = Math.floor(s / 60)
  const rest = s % 60
  return `${String(m).padStart(2, "0")}:${String(rest).padStart(2, "0")}`
}

export default function Player() {
  const { t } = useI18n()
  const app = useAppState()
  const {
    songs,
    current,
    state,
    error,
    booted,
    connecting,
    settings,
    repeatAll,
  } = app
  const [dragPos, setDragPos] = useState<number | null>(null)
  const [query, setQuery] = useState("")
  const currentRowRef = useRef<HTMLLIElement | null>(null)

  // 当前曲变化时把行滚进可视区（block: nearest 已可见时不滚动）
  useEffect(() => {
    currentRowRef.current?.scrollIntoView({ block: "nearest", behavior: "smooth" })
  }, [current?.id])

  // 键盘快捷键（输入框/可编辑区聚焦时不拦截，交给原生编辑）：
  // 空格 播放/暂停 · ←/→ ±10 秒 · ↑/↓ 音量 · n/p 下一首/上一首
  const stateRef = useRef(state)
  useEffect(() => {
    stateRef.current = state
  }, [state])
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = document.activeElement as HTMLElement | null
      const tag = el?.tagName
      if (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        el?.isContentEditable
      ) {
        return
      }
      const s = stateRef.current
      switch (e.key) {
        case " ":
          e.preventDefault()
          void app.toggle()
          break
        case "ArrowRight":
          e.preventDefault()
          void app.seek(Math.max(0, (s?.position ?? 0) + 10))
          break
        case "ArrowLeft":
          e.preventDefault()
          void app.seek(Math.max(0, (s?.position ?? 0) - 10))
          break
        case "ArrowUp":
          e.preventDefault()
          void app.setVolume(Math.min(1, (s?.volume ?? 1) + 0.05))
          break
        case "ArrowDown":
          e.preventDefault()
          void app.setVolume(Math.max(0, (s?.volume ?? 1) - 0.05))
          break
        case "n":
        case "N":
          void app.next()
          break
        case "p":
        case "P":
          void app.prev()
          break
        default:
          break
      }
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
    // app 各回调均为 useCallback 稳定引用；state 经 stateRef 读取
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [app.toggle, app.seek, app.setVolume, app.next, app.prev])

  // 搜索过滤：标题/文件名/艺术家/专辑不区分大小写子串匹配；
  // 保留原索引使轨道号在过滤时不跳动（hooks 须先于下方 booted 早返回）
  const filtered = useMemo(() => {
    const indexed = songs.map((song, index) => ({ song, index }))
    const q = query.trim().toLowerCase()
    if (!q) return indexed
    return indexed.filter(({ song }) =>
      `${song.title} ${song.name} ${song.artist?.name ?? ""} ${
        song.album?.name ?? ""
      } ${song.albumartist?.name ?? ""}`
        .toLowerCase()
        .includes(q)
    )
  }, [songs, query])

  if (!booted) {
    return (
      <div className="flex flex-col gap-6 lg:flex-row" aria-busy>
        <div className="shrink-0 lg:w-96">
          <Card>
            <CardContent className="flex flex-col gap-4">
              <Skeleton className="aspect-square w-full rounded-xl" />
              <Skeleton className="mx-auto h-5 w-3/5" />
              <Skeleton className="mx-auto h-4 w-2/5" />
              <Skeleton className="h-2 w-full" />
              <div className="flex items-center justify-center gap-2">
                <Skeleton className="size-10 rounded-full" />
                <Skeleton className="size-12 rounded-full" />
                <Skeleton className="size-10 rounded-full" />
              </div>
              <Skeleton className="h-2 w-full" />
            </CardContent>
          </Card>
        </div>
        <div className="min-w-0 flex-1">
          <Card>
            <CardHeader>
              <Skeleton className="h-6 w-32" />
              <Skeleton className="h-4 w-24" />
            </CardHeader>
            <CardContent className="flex flex-col gap-3">
              {Array.from({ length: 6 }).map((_, i) => (
                <div key={i} className="flex items-center gap-3">
                  <Skeleton className="size-10 shrink-0 rounded-md" />
                  <div className="flex min-w-0 flex-1 flex-col gap-1.5">
                    <Skeleton className="h-4 w-2/3" />
                    <Skeleton className="h-3 w-1/3" />
                  </div>
                  <Skeleton className="h-3 w-10 shrink-0" />
                </div>
              ))}
            </CardContent>
          </Card>
        </div>
      </div>
    )
  }

  const duration = state?.duration ?? current?.time ?? 0
  const position = dragPos ?? state?.position ?? 0
  const playing = state?.playing ?? false
  const muted = state?.muted ?? false

  const commitDrag = () => {
    if (dragPos !== null) {
      void app.seek(dragPos)
      setDragPos(null)
    }
  }

  // 上一首：播放超过 3 秒时先重播当前曲（桌面播放器通用行为）
  const onPrev = () => {
    if ((state?.position ?? 0) > 3) {
      void app.seek(0)
    } else {
      void app.prev()
    }
  }

  return (
    <div className="flex flex-col gap-6 lg:flex-row">
      {/* 正在播放 */}
      <div className="shrink-0 lg:w-80">
        <Card>
          <CardContent className="flex flex-col gap-4">
            <div className="text-xs font-medium tracking-wide text-muted-foreground uppercase">
              {t("player.nowPlaying")}
            </div>
            <div className="relative mx-auto w-full max-w-sm sm:max-w-md lg:max-w-none">
              <img
                src={current?.art || defaultCover}
                alt=""
                aria-hidden
                className="pointer-events-none absolute inset-0 scale-110 object-cover opacity-30 blur-2xl"
              />
              <img
                src={current?.art || defaultCover}
                alt={current ? current.title : t("app.name")}
                className="relative aspect-square w-full rounded-xl object-cover shadow-lg"
              />
            </div>
            <div className="text-center">
              <div className="truncate text-lg font-semibold">
                {current
                  ? current.title || current.name
                  : t("player.noAvailableMusic")}
              </div>
              <div className="truncate text-sm text-muted-foreground">
                {current
                  ? `${current.artist?.name ?? ""} · ${current.album?.name ?? ""}`
                  : "\u00a0"}
              </div>
            </div>

            {/* 进度条：拖动期间本地显示，松开/键盘提交 seek */}
            <div className="flex items-center gap-2 text-xs text-muted-foreground">
              <span className="w-10 text-right tabular-nums">
                {formatTime(position)}
              </span>
              <Slider
                min={0}
                max={Math.max(duration, 1)}
                step={1}
                value={position}
                disabled={!current || duration <= 0}
                onChange={(e) => setDragPos(Number(e.target.value))}
                onPointerUp={commitDrag}
                onKeyUp={commitDrag}
                aria-label={t("player.seek")}
              />
              <span className="w-10 tabular-nums">{formatTime(duration)}</span>
            </div>

            {/* 播控 */}
            <div className="flex items-center justify-center gap-2">
              <Button
                variant={settings?.randomizer ? "secondary" : "ghost"}
                size="icon"
                aria-pressed={settings?.randomizer ?? false}
                title={t("player.shuffle")}
                onClick={() => void app.toggleRandomizer()}
              >
                <Shuffle />
              </Button>
              <Button
                variant="ghost"
                size="icon"
                disabled={!current}
                onClick={onPrev}
              >
                <SkipBack />
              </Button>
              <Button
                size="icon-lg"
                disabled={!current}
                onClick={() => void app.toggle()}
              >
                {playing ? <Pause /> : <Play />}
              </Button>
              <Button
                variant="ghost"
                size="icon"
                disabled={!app.canNext}
                onClick={() => void app.next()}
              >
                <SkipForward />
              </Button>
              <Button
                variant={repeatAll ? "secondary" : "ghost"}
                size="icon"
                aria-pressed={repeatAll}
                title={t("player.repeatAll")}
                onClick={() => app.toggleRepeatAll()}
              >
                <Repeat />
              </Button>
            </div>

            {/* 音量 */}
            <div className="flex items-center gap-2">
              <Button
                variant="ghost"
                size="icon-sm"
                title={t("player.volume")}
                onClick={() => void app.setMuted(!muted)}
              >
                {muted ? <VolumeX /> : <Volume2 />}
              </Button>
              <Slider
                min={0}
                max={1}
                step={0.01}
                value={state?.volume ?? 1}
                onChange={(e) => void app.setVolume(Number(e.target.value))}
                aria-label={t("player.volume")}
              />
              <span className="w-8 text-right text-xs tabular-nums text-muted-foreground">
                {Math.round((state?.volume ?? 1) * 100)}
              </span>
            </div>
          </CardContent>
        </Card>

        {connecting && (
          <div className="mt-2 text-center text-xs text-muted-foreground">
            {t("player.connecting")}
          </div>
        )}
        {error && (
          <div className="mt-2 flex items-start justify-between gap-2 rounded-lg bg-destructive/10 px-3 py-2 text-sm text-destructive">
            <span>
              {t("player.error")}: {error}
            </span>
            <Button
              variant="ghost"
              size="icon-xs"
              aria-label={t("common.dismiss")}
              onClick={app.clearError}
            >
              <X />
            </Button>
          </div>
        )}
      </div>

      {/* 歌曲列表 */}
      <div className="min-w-0 flex-1">
        <Card>
          <CardHeader>
            <CardTitle>{t("nav.player")}</CardTitle>
            <CardDescription>
              {query.trim()
                ? t("player.searchCount", {
                    size: filtered.length,
                    total: songs.length,
                  })
                : t("player.songCount", { size: songs.length })}
            </CardDescription>
            <CardAction>
              <InputGroup className="w-40 sm:w-56">
                <InputGroupAddon>
                  <Search />
                </InputGroupAddon>
                <InputGroupInput
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t("player.search")}
                  aria-label={t("player.search")}
                />
              </InputGroup>
            </CardAction>
          </CardHeader>
          <CardContent>
            {songs.length === 0 ? (
              <div className="py-8 text-center text-muted-foreground">
                {settings?.ampacheURL ? (
                  t("player.noAvailableMusic")
                ) : (
                  <>
                    {t("player.noServer")}
                    <div className="mt-3">
                      <Button render={<Link to="/setting" />}>
                        {t("player.configureServer")}
                      </Button>
                    </div>
                  </>
                )}
              </div>
            ) : filtered.length === 0 ? (
              <div className="py-8 text-center text-muted-foreground">
                {t("player.noResults")}
              </div>
            ) : (
              <ul className="max-h-[60vh] divide-y overflow-y-auto">
                {filtered.map(({ song, index }) => {
                  const isCurrent = current?.id === song.id
                  return (
                    <li key={song.id} ref={isCurrent ? currentRowRef : undefined}>
                      <button
                        type="button"
                        onClick={() => void app.playSong(song)}
                        className={cn(
                          "flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left",
                          isCurrent ? "bg-accent" : "hover:bg-muted"
                        )}
                      >
                        <span className="w-6 shrink-0 text-right text-xs tabular-nums text-muted-foreground">
                          {song.track ?? index + 1}
                        </span>
                        <span className="relative size-10 shrink-0 overflow-hidden rounded-md">
                          <img
                            src={song.art || defaultCover}
                            alt=""
                            className="size-full object-cover"
                          />
                          {isCurrent && (
                            <span className="absolute inset-0 flex items-center justify-center bg-black/45">
                              {playing ? (
                                <span className="flex h-3.5 items-end gap-[2px]">
                                  <span className="eq-bar h-full w-[3px] rounded-full bg-white" />
                                  <span
                                    className="eq-bar h-full w-[3px] rounded-full bg-white"
                                    style={{ animationDelay: "0.15s" }}
                                  />
                                  <span
                                    className="eq-bar h-full w-[3px] rounded-full bg-white"
                                    style={{ animationDelay: "0.3s" }}
                                  />
                                </span>
                              ) : (
                                <Pause className="size-4 text-white" />
                              )}
                            </span>
                          )}
                        </span>
                        <span className="min-w-0 flex-1">
                          <span
                            className={cn(
                              "block truncate",
                              isCurrent && "font-medium"
                            )}
                          >
                            {song.title || song.name}
                          </span>
                          <span className="block truncate text-xs text-muted-foreground">
                            {song.artist?.name} · {song.album?.name}
                          </span>
                          {(song.format || song.bitrate || song.year) && (
                            <span className="block truncate text-xs text-muted-foreground/70">
                              {[
                                song.format,
                                // Ampache 的 bitrate 单位是 bps，换算为 kbps 显示
                                song.bitrate
                                  ? `${Math.round(song.bitrate / 1000)} kbps`
                                  : null,
                                song.year ? String(song.year) : null,
                              ]
                                .filter(Boolean)
                                .join(" · ")}
                            </span>
                          )}
                        </span>
                        <span className="shrink-0 text-xs tabular-nums text-muted-foreground">
                          {formatTime(song.time)}
                        </span>
                      </button>
                    </li>
                  )
                })}
              </ul>
            )}
          </CardContent>
        </Card>
      </div>
    </div>
  )
}
