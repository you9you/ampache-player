import type { MouseEvent } from "react"
import { Link, NavLink, Outlet } from "react-router"
import {
  Moon,
  Music2,
  Pause,
  Play,
  SkipBack,
  SkipForward,
  Sun,
  Volume2,
  VolumeX,
} from "lucide-react"
import { Button } from "@/components/ui/button"
import { useTheme } from "@/components/theme-provider"
import { useI18n } from "@/lib/i18n"
import { useAppState } from "@/lib/state"
import { cn } from "@/lib/utils"
import defaultCover from "@/assets/cover.webp"

function formatTime(seconds?: number | null): string {
  if (!seconds || seconds < 0) return "00:00"
  const s = Math.floor(seconds)
  const m = Math.floor(s / 60)
  const rest = s % 60
  return `${String(m).padStart(2, "0")}:${String(rest).padStart(2, "0")}`
}

function navClass({ isActive }: { isActive: boolean }) {
  return cn(
    "rounded-md px-2 py-1 transition-colors",
    isActive
      ? "bg-muted font-medium text-foreground"
      : "text-muted-foreground hover:text-foreground"
  )
}

/** 常驻底部迷你播放条：切到设置/关于页时仍可见当前曲并可控制播放。
 * 顶部细条点击 seek；无当前曲时不渲染。 */
function MiniPlayer() {
  const { t } = useI18n()
  const app = useAppState()
  const { current, state } = app
  if (!current) return null

  const duration = state?.duration ?? current.time ?? 0
  const position = state?.position ?? 0
  const playing = state?.playing ?? false
  const muted = state?.muted ?? false
  const progress =
    duration > 0 ? Math.min(100, Math.max(0, (position / duration) * 100)) : 0

  const onSeekBarClick = (e: MouseEvent<HTMLDivElement>) => {
    if (duration <= 0) return
    const rect = e.currentTarget.getBoundingClientRect()
    const ratio = (e.clientX - rect.left) / rect.width
    void app.seek(Math.min(duration, Math.max(0, ratio * duration)))
  }

  return (
    <footer className="sticky bottom-0 z-20 border-t bg-background/95 backdrop-blur">
      <div
        className="h-1.5 w-full cursor-pointer bg-muted"
        role="progressbar"
        aria-label={t("player.seek")}
        aria-valuenow={Math.floor(position)}
        aria-valuemax={Math.floor(duration)}
        title={t("player.seek")}
        onClick={onSeekBarClick}
      >
        <div className="h-full bg-primary" style={{ width: `${progress}%` }} />
      </div>
      <div className="mx-auto flex w-full max-w-6xl items-center gap-3 px-4 py-2">
        <Link
          to="/"
          className="flex min-w-0 flex-1 items-center gap-3 sm:flex-none sm:gap-3"
        >
          <img
            src={current.art || defaultCover}
            alt=""
            className="size-10 shrink-0 rounded-md object-cover"
          />
          <span className="min-w-0 sm:w-56">
            <span className="block truncate text-sm font-medium">
              {current.title || current.name}
            </span>
            <span className="block truncate text-xs text-muted-foreground">
              {current.artist?.name} · {current.album?.name}
            </span>
          </span>
        </Link>
        <div className="mx-auto flex shrink-0 items-center gap-1">
          <Button
            variant="ghost"
            size="icon"
            disabled={!app.canPrev}
            aria-label={t("player.previous")}
            onClick={() => void app.prev()}
          >
            <SkipBack />
          </Button>
          <Button
            size="icon"
            aria-label={playing ? t("player.pause") : t("player.play")}
            onClick={() => void app.toggle()}
          >
            {playing ? <Pause /> : <Play />}
          </Button>
          <Button
            variant="ghost"
            size="icon"
            disabled={!app.canNext}
            aria-label={t("player.next")}
            onClick={() => void app.next()}
          >
            <SkipForward />
          </Button>
        </div>
        <div className="flex shrink-0 items-center gap-2 text-xs tabular-nums text-muted-foreground">
          <span>
            {formatTime(position)} / {formatTime(duration)}
          </span>
          <Button
            variant="ghost"
            size="icon-sm"
            aria-label={t("player.volume")}
            onClick={() => void app.setMuted(!muted)}
          >
            {muted ? <VolumeX /> : <Volume2 />}
          </Button>
        </div>
      </div>
    </footer>
  )
}

export default function Layout() {
  const { theme, setTheme } = useTheme()
  const { t } = useI18n()

  return (
    <div className="flex min-h-svh flex-col">
      <header className="border-b">
        <div className="mx-auto flex w-full max-w-6xl items-center justify-between gap-4 px-4 py-3">
          <nav className="flex min-w-0 flex-wrap items-center gap-2 text-sm sm:gap-6">
            <span className="flex items-center gap-2 font-bold">
              <Music2 className="size-4 text-primary" />
              {t("app.name")}
            </span>
            <NavLink to="/" end className={navClass}>
              {t("nav.player")}
            </NavLink>
            <NavLink to="/setting" className={navClass}>
              {t("nav.setting")}
            </NavLink>
            <NavLink to="/about" className={navClass}>
              {t("nav.about")}
            </NavLink>
          </nav>
          <Button
            variant="outline"
            size="sm"
            title="Toggle theme"
            aria-label="Toggle theme"
            onClick={() => setTheme(theme === "dark" ? "light" : "dark")}
          >
            {theme === "dark" ? <Sun /> : <Moon />}
          </Button>
        </div>
      </header>
      <main className="mx-auto w-full max-w-6xl flex-1 px-4 py-8">
        <Outlet />
      </main>
      <MiniPlayer />
    </div>
  )
}
