/** 设置默认值与「缺字段合并 / 损坏回退」纯函数（不依赖 Tauri，node 环境可测）。 */
import type { AppSettings } from "./types"

export const defaultSettings: AppSettings = {
  language: "en",
  ampacheURL: "",
  ampacheAuthType: "User / Password",
  ampacheUsername: "",
  ampachePassword: "",
  ampacheApiKey: "",
  randomizer: false,
  repeatAll: true,
  volume: 1,
}

/** 把已解析的 setting.json 内容合并到默认值：缺字段补默认；非对象输入回退默认。 */
export function mergeSettings(parsed: unknown): AppSettings {
  if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) {
    return { ...defaultSettings }
  }
  return {
    ...defaultSettings,
    ...(parsed as Partial<AppSettings>),
  }
}

/** 机密字段（存系统钥匙串，setting.json 只落脱敏副本）。 */
export const SECRET_FIELDS = ["ampachePassword", "ampacheApiKey"] as const
export type SecretField = (typeof SECRET_FIELDS)[number]

/** 脱敏副本：机密字段清空（落盘前用，机密已入钥匙串时）。 */
export function redactSecrets(settings: AppSettings): AppSettings {
  return { ...settings, ampachePassword: "", ampacheApiKey: "" }
}

/** 把钥匙串读回的机密回填到设置（仅覆盖非空值；无值时保留原值）。 */
export function applySecrets(
  settings: AppSettings,
  secrets: Partial<Record<SecretField, string | null | undefined>>
): AppSettings {
  const next = { ...settings }
  for (const field of SECRET_FIELDS) {
    const value = secrets[field]
    if (typeof value === "string" && value !== "") {
      next[field] = value
    }
  }
  return next
}
