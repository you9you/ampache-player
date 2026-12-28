import { useMemo, useState } from "react"
import {
  Pause,
  Play,
  Search,
  Shuffle,
  SkipBack,
  SkipForward,
  Volume2,
  VolumeX,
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
import { Slider } from "@/components/ui/slider"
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
  const { songs, current, state, error, booted, connecting, settings } = app
  const [dragPos, setDragPos] = useState<number | null>(null)
  const [query, setQuery] = useState("")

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
      <div className="py-16 text-center text-muted-foreground">
        {t("player.loading")}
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

  return (
    <div className="flex flex-col gap-6 lg:flex-row">
      {/* 正在播放 */}
      <div className="shrink-0 lg:w-96">
        <Card>
          <CardContent className="flex flex-col gap-4">
            <img
              src={current?.art || defaultCover}
              alt={current ? current.title : t("app.name")}
              className="aspect-square w-full rounded-xl object-cover shadow-lg"
            />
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
              />
              <span className="w-10 tabular-nums">{formatTime(duration)}</span>
            </div>

            {/* 播控 */}
            <div className="flex items-center justify-center gap-2">
              <Button
                variant="ghost"
                size="icon"
                disabled={!app.canPrev}
                onClick={() => void app.prev()}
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

            {settings?.randomizer && (
              <div className="flex items-center justify-center gap-1 text-xs text-muted-foreground">
                <Shuffle className="size-3" />
                {t("player.shuffle")}
              </div>
            )}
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
            <button
              type="button"
              className="underline"
              onClick={app.clearError}
            >
              ×
            </button>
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
              <div className="relative">
                <Search className="absolute top-1/2 left-2.5 size-3.5 -translate-y-1/2 text-muted-foreground" />
                <input
                  value={query}
                  onChange={(e) => setQuery(e.target.value)}
                  placeholder={t("player.search")}
                  aria-label={t("player.search")}
                  className="h-8 w-40 rounded-lg border border-input bg-background pr-2 pl-8 text-sm outline-none placeholder:text-muted-foreground focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50 sm:w-56"
                />
              </div>
            </CardAction>
          </CardHeader>
          <CardContent>
            {songs.length === 0 ? (
              <div className="py-8 text-center text-muted-foreground">
                {settings?.ampacheURL
                  ? t("player.noAvailableMusic")
                  : t("player.noServer")}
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
                    <li key={song.id}>
                      <button
                        type="button"
                        onClick={() => void app.playSong(song)}
                        className={cn(
                          "flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left hover:bg-muted",
                          isCurrent && "bg-accent"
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
                          <span className="block truncate">
                            {song.title || song.name}
                          </span>
                          <span className="block truncate text-xs text-muted-foreground">
                            {song.artist?.name} · {song.album?.name}
                          </span>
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
