import { useEffect, useState } from "react"
import { Button } from "@/components/ui/button"
import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import {
  Field,
  FieldGroup,
  FieldLabel,
} from "@/components/ui/field"
import { Input } from "@/components/ui/input"
import { Switch } from "@/components/ui/switch"
import {
  ToggleGroup,
  ToggleGroupItem,
} from "@/components/ui/toggle-group"
import { Skeleton } from "@/components/ui/skeleton"
import { useAppState } from "@/lib/state"
import { useI18n } from "@/lib/i18n"
import { readSetting, writeSetting } from "@/lib/settings"
import { ampachePing, secretsKeyringAvailable } from "@/lib/tauri"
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
  // 系统钥匙串不可用时密码/ApiKey 会回退明文落盘：进页探测一次点亮提醒
  const [keyringDown, setKeyringDown] = useState(false)
  useEffect(() => {
    let alive = true
    void secretsKeyringAvailable()
      .then((ok) => {
        if (alive) setKeyringDown(!ok)
      })
      .catch(() => {
        if (alive) setKeyringDown(true)
      })
    return () => {
      alive = false
    }
  }, [])

  // app.settings 仅在启动/保存重连/播放页切随机时变化，编辑中不会被冲掉；
  // 每次变化都同步，保证切回设置页时表单与持久化状态一致。
  // 渲染期比对上一份 settings 同步（React 官方「props 变化时调整 state」模式，
  // 避免 effect 内同步 setState 引发级联渲染）。
  const [syncedSettings, setSyncedSettings] = useState<AppSettings | null>(null)
  if (app.settings !== syncedSettings) {
    setSyncedSettings(app.settings)
    setForm(app.settings)
  }

  if (!form) {
    return (
      <div className="flex flex-col gap-6 lg:flex-row" aria-busy>
        <Card className="shrink-0 lg:w-96">
          <CardHeader>
            <Skeleton className="h-6 w-24" />
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            {Array.from({ length: 5 }).map((_, i) => (
              <div key={i} className="flex flex-col gap-1.5">
                <Skeleton className="h-4 w-1/3" />
                <Skeleton className="h-8 w-full" />
              </div>
            ))}
            <Skeleton className="h-8 w-32" />
          </CardContent>
        </Card>
        <Card className="min-w-0 flex-1">
          <CardHeader>
            <Skeleton className="h-6 w-32" />
            <Skeleton className="h-4 w-40" />
          </CardHeader>
          <CardContent>
            <Skeleton className="h-8 w-40" />
          </CardContent>
        </Card>
      </div>
    )
  }

  const set = (patch: Partial<AppSettings>) => setForm({ ...form, ...patch })

  const onSave = async () => {
    setBusy(true)
    setStatus(null)
    try {
      const { plaintextFallback } = await writeSetting(form)
      if (plaintextFallback) {
        setKeyringDown(true)
      }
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

  return (
    <div className="flex flex-col gap-6 lg:flex-row">
      {/* 设置表单 */}
      <div className="shrink-0 lg:w-96">
        <Card>
          <CardHeader>
            <CardTitle>{t("nav.setting")}</CardTitle>
          </CardHeader>
          <CardContent className="flex flex-col gap-4">
            <FieldGroup>
              <Field>
                <FieldLabel>{t("setting.language")}</FieldLabel>
                <ToggleGroup
                  value={[form.language]}
                  variant="outline"
                  spacing={0}
                  onValueChange={(v) => {
                    const next = v[0]
                    if (!next) return
                    const lang = next === "zh-CN" ? "zh-CN" : "en"
                    set({ language: next })
                    setLang(lang)
                    // 语言即时持久化：只改已存 settings 的 language，不整包写未保存的表单
                    void (async () => {
                      try {
                        const stored = await readSetting()
                        await writeSetting({ ...stored, language: lang })
                      } catch {
                        // 语言切换本身已生效，落盘失败不打断表单编辑
                      }
                    })()
                  }}
                >
                  <ToggleGroupItem value="en">English</ToggleGroupItem>
                  <ToggleGroupItem value="zh-CN">中文(中国)</ToggleGroupItem>
                </ToggleGroup>
              </Field>

              <Field>
                <FieldLabel htmlFor="ampacheURL">{t("setting.ampacheURL")}</FieldLabel>
                <Input
                  id="ampacheURL"
                  value={form.ampacheURL}
                  placeholder="https://example.com/apps/music/ampache"
                  onChange={(e) => set({ ampacheURL: e.target.value })}
                />
              </Field>

              <Field>
                <FieldLabel>{t("setting.ampacheAuthType")}</FieldLabel>
                <ToggleGroup
                  value={[form.ampacheAuthType]}
                  variant="outline"
                  spacing={0}
                  onValueChange={(v) => {
                    if (v[0]) set({ ampacheAuthType: v[0] as AuthType })
                  }}
                >
                  {AUTH_TYPES.map((type) => (
                    <ToggleGroupItem key={type} value={type}>
                      {type}
                    </ToggleGroupItem>
                  ))}
                </ToggleGroup>
              </Field>

              <Field>
                <FieldLabel htmlFor="ampacheUsername">{t("setting.ampacheUsername")}</FieldLabel>
                <Input
                  id="ampacheUsername"
                  value={form.ampacheUsername}
                  onChange={(e) => set({ ampacheUsername: e.target.value })}
                />
              </Field>

              <Field>
                <FieldLabel htmlFor="secret">{secretLabel}</FieldLabel>
                {keyringDown && (
                  <p className="rounded-lg bg-destructive/10 px-3 py-2 text-sm break-words text-destructive">
                    {t("setting.keyringUnavailable")}
                  </p>
                )}
                <Input
                  id="secret"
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
              </Field>

              <Field orientation="horizontal">
                <Switch
                  id="randomizer"
                  checked={form.randomizer}
                  onCheckedChange={(v) => set({ randomizer: v })}
                />
                <FieldLabel htmlFor="randomizer">{t("setting.randomizer")}</FieldLabel>
              </Field>
            </FieldGroup>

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
            <CardTitle>{t("setting.serverStatus")}</CardTitle>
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