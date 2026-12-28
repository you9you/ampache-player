import { NavLink, Outlet } from "react-router"
import { Moon, Music2, Sun } from "lucide-react"
import { Button } from "@/components/ui/button"
import { useTheme } from "@/components/theme-provider"
import { useI18n } from "@/lib/i18n"
import { cn } from "@/lib/utils"

function navClass({ isActive }: { isActive: boolean }) {
  return cn(
    "rounded-md px-2 py-1 transition-colors",
    isActive
      ? "bg-muted font-medium text-foreground"
      : "text-muted-foreground hover:text-foreground"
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
    </div>
  )
}