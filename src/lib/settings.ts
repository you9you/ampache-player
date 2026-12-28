/** 设置持久化：$APPCONFIG/data/setting.json（plugin-fs v2 API）。 */
import { join } from "@tauri-apps/api/path"
import {
  BaseDirectory,
  exists,
  mkdir,
  readTextFile,
  writeTextFile,
} from "@tauri-apps/plugin-fs"

import type { AppSettings } from "./types"

const dir = BaseDirectory.AppConfig

export const defaultSettings: AppSettings = {
  language: "en",
  ampacheURL: "",
  ampacheAuthType: "User / Password",
  ampacheUsername: "",
  ampachePassword: "",
  ampacheApiKey: "",
  randomizer: false,
  volume: 1,
}

export async function readSetting(): Promise<AppSettings> {
  const filePath = await join("data", "setting.json")
  try {
    const raw = await readTextFile(filePath, { baseDir: dir })
    // 与默认值合并：旧版 setting.json 可能缺字段
    return {
      ...defaultSettings,
      ...(JSON.parse(raw) as Partial<AppSettings>),
    }
  } catch {
    return { ...defaultSettings }
  }
}

export async function writeSetting(settings: AppSettings): Promise<void> {
  if (!(await exists("data", { baseDir: dir }))) {
    await mkdir("data", { baseDir: dir, recursive: true })
  }
  const filePath = await join("data", "setting.json")
  await writeTextFile(filePath, JSON.stringify(settings), { baseDir: dir })
}