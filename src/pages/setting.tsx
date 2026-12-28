import { useEffect, useState } from "react"
import { Button } from "@/components/ui/button"
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import { useAppState } from "@/lib/state"
import { useI18n } from "@/lib/i18n"
import { writeSetting } from "@/lib/settings"
import { ampachePing } from "@/lib/tauri"
import type { AppSettings, AuthType } from "@/lib/types"
import { cn } from "@/lib/utils"

const AUTH_TYPES: AuthType[] = ["User / Password", "User / ApiKey"]

export default function Setting() {
  const { t, setLang } = useI18n()
  const app = useAppState()
  const [form, setForm] = useState<AppSettings | null>(null)
  const [status, setStatus] = useState<{ ok: boolean; text: string } | null>(
    null
  )
  const [busy, setBusy] = useState(false)

  useEffect(() => {
    if (app.settings && !form) setForm(app.settings)
  }, [app.settings, form])

  if (!form) {
    return (
      <div className="py-16 text-center text-muted-foreground">
        {t("player.loading")}
      </div>
    )
  }

  const set = (patch: Partial<AppSettings>) => setForm({ ...form, ...patch })

  const onSave = async () => {
    setBusy(true)
    setStatus(null)
    try {
      await writeSetting(form)
      if (form.ampacheURL && form.ampacheUsername) {
        await app.connect(form)
      }
      setStatus({ ok: true, text: t("setting.savedSuccessfully") })
    } catch (e) {
      setStatus({ ok: false, text: e instanceof Error ? e.message : String(e) })
    } finally {
      setBusy(false)
    }
  }

  const onTest = async () => {
    setBusy(true)
    setStatus(null)
    try {
      const info = await ampachePing(form.ampacheURL || null)
      setStatus({
        ok: true,
        text: `${t("setting.testedSuccessfully")}: ${info.server} (${info.version}:${info.compatible})`,
      })
    } catch (e) {
      setStatus({ ok: false, text: e instanceof Error ? e.message : String(e) })
    } finally {
      setBusy(false)
    }
  }

  const onFetchSongs = async () => {
    setBusy(true)
    setStatus(null)
    try {
      await app.refreshSongs()
      setStatus({ ok: true, text: t("loadedSuccessfully") })
    } catch (e) {
      setStatus({ ok: false, text: e instanceof Error ? e.message : String(e) })
    } finally {
      setBusy(false)
    }
  }

  const isApiKey = form.ampacheAuthType === "User / ApiKey"
  const secretLabel = isApiKey
    ? t("setting.ampacheApiKey")
    : t("setting.ampachePassword")
  const secretValue = isApiKey ? form.ampacheApiKey : form.ampachePassword

  const inputClass =
    "h-8 rounded-lg border border-input bg-background px-2 text-sm outline-none focus-visible:border-ring focus-visible:ring-3 focus-visible:ring-ring/50"

  return (
    <div className="flex flex-col gap-6 lg:flex-row">
      {/* 设置表单 */}
      <div className="shrink-0 lg:w-96">
        <Card>
          <CardHeader>
            <CardTitle>{t("nav.setting")}</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <label className="flex flex-col gap-1 text-sm">
              <span className="text-muted-foreground">
                {t("setting.language")}
              </span>
              <select
                className={inputClass}
                value={form.language}
                onChange={(e) => {
                  set({ language: e.target.value })
                  setLang(e.target.value === "zh-CN" ? "zh-CN" : "en")
                }}
              >
                <option value="en">English</option>
                <option value="zh-CN">中文(中国)</option>
              </select>
            </label>

            <label className="flex flex-col gap-1 text-sm">
              <span className="text-muted-foreground">
                {t("setting.ampacheURL")}
              </span>
              <input
                className={inputClass}
                value={form.ampacheURL}
                placeholder="https://example.com/apps/music/ampache"
                onChange={(e) => set({ ampacheURL: e.target.value })}
              />
            </label>

            <div className="flex flex-col gap-1 text-sm">
              <span className="text-muted-foreground">
                {t("setting.ampacheAuthType")}
              </span>
              <div className="flex gap-4">
                {AUTH_TYPES.map((type) => (
                  <label key={type} className="flex items-center gap-1.5">
                    <input
                      type="radio"
                      name="authType"
                      checked={form.ampacheAuthType === type}
                      onChange={() => set({ ampacheAuthType: type })}
                    />
                    {type}
                  </label>
                ))}
              </div>
            </div>

            <label className="flex flex-col gap-1 text-sm">
              <span className="text-muted-foreground">
                {t("setting.ampacheUsername")}
              </span>
              <input
                className={inputClass}
                value={form.ampacheUsername}
                onChange={(e) => set({ ampacheUsername: e.target.value })}
              />
            </label>

            <label className="flex flex-col gap-1 text-sm">
              <span className="text-muted-foreground">{secretLabel}</span>
              <input
                className={inputClass}
                type="password"
                value={secretValue}
                onChange={(e) =>
                  set(
                    isApiKey
                      ? { ampacheApiKey: e.target.value }
                      : { ampachePassword: e.target.value }
                  )
                }
              />
            </label>

            <label className="flex items-center gap-2 text-sm">
              <input
                type="checkbox"
                checked={form.randomizer}
                onChange={(e) => set({ randomizer: e.target.checked })}
              />
              {t("setting.randomizer")}
            </label>

            <div className="flex gap-2">
              <Button disabled={busy} onClick={() => void onSave()}>
                {t("setting.save")}
              </Button>
              <Button
                variant="outline"
                disabled={busy}
                onClick={() => void onTest()}
              >
                {t("setting.test")}
              </Button>
            </div>

            {status && (
              <div
                className={cn(
                  "rounded-lg px-3 py-2 text-sm break-words",
                  status.ok
                    ? "bg-muted text-foreground"
                    : "bg-destructive/10 text-destructive"
                )}
              >
                {status.text}
              </div>
            )}
          </CardContent>
        </Card>
      </div>

      {/* 服务器状态 */}
      <div className="min-w-0 flex-1">
        <Card>
          <CardHeader>
            <CardTitle>{t("setting.ampacheURL")}</CardTitle>
            <CardDescription>
              {app.session
                ? t("setting.serverSongSize", { size: app.session.songs })
                : t("setting.notConnected")}
            </CardDescription>
          </CardHeader>
          <CardContent className="flex flex-col gap-3">
            <div>
              <Button
                variant="outline"
                disabled={busy || !app.session}
                onClick={() => void onFetchSongs()}
              >
                {t("setting.getSongFromServer")}
              </Button>
            </div>
            <div className="text-sm text-muted-foreground">
              {t("setting.localSongSize", { size: app.songs.length })}
            </div>
          </CardContent>
        </Card>
      </div>
    </div>
  )
}