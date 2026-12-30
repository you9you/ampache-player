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
