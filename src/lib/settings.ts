/** 设置持久化：$APPCONFIG/data/setting.json（plugin-fs v2 API）。
 *
 * 机密（密码 / ApiKey）优先存系统钥匙串（Rust `secrets` 命令），setting.json
 * 只落脱敏副本（参照 FluxShell 的密钥环套路）。钥匙串不可用时回退明文并由
 * `writeSetting` 的返回值告知调用方告警；旧版 setting.json 里的明文机密在
 * 钥匙串可用时于读取时顺带迁移入串并改写脱敏文件。
 */
import { join } from "@tauri-apps/api/path"
import {
  BaseDirectory,
  exists,
  mkdir,
  readTextFile,
  writeTextFile,
} from "@tauri-apps/plugin-fs"

import {
  SECRET_FIELDS,
  applySecrets,
  defaultSettings,
  mergeSettings,
} from "./settings-merge"
import {
  secretDelete,
  secretGet,
  secretSet,
  secretsKeyringAvailable,
} from "./tauri"
import type { AppSettings } from "./types"

export { defaultSettings } from "./settings-merge"

const dir = BaseDirectory.AppConfig

async function settingPath(): Promise<string> {
  return join("data", "setting.json")
}

async function writeJsonFile(settings: AppSettings): Promise<void> {
  if (!(await exists("data", { baseDir: dir }))) {
    await mkdir("data", { baseDir: dir, recursive: true })
  }
  await writeTextFile(await settingPath(), JSON.stringify(settings), {
    baseDir: dir,
  })
}

/** 钥匙串探测（失败按不可用处理，不打断设置读写）。 */
async function keyringAvailable(): Promise<boolean> {
  try {
    return await secretsKeyringAvailable()
  } catch {
    return false
  }
}

export async function readSetting(): Promise<AppSettings> {
  let settings: AppSettings
  try {
    const raw = await readTextFile(await settingPath(), { baseDir: dir })
    // 与默认值合并：旧版 setting.json 可能缺字段
    settings = mergeSettings(JSON.parse(raw))
  } catch {
    settings = { ...defaultSettings }
  }

  if (!(await keyringAvailable())) {
    return settings // 钥匙串不可用：原样返回（可能含旧版明文机密）
  }

  try {
    const secrets: Partial<Record<(typeof SECRET_FIELDS)[number], string>> = {}
    let migrated = false
    for (const field of SECRET_FIELDS) {
      const stored = settings[field]
      if (stored !== "") {
        // 旧版明文残留：入串成功才脱敏迁移（读回校验由 Rust 侧负责）
        if (await secretSet(field, stored)) {
          settings[field] = ""
          migrated = true
        }
        continue
      }
      const value = await secretGet(field)
      if (value) {
        secrets[field] = value
      }
    }
    settings = applySecrets(settings, secrets)
    if (migrated) {
      await writeJsonFile(settings)
    }
  } catch {
    // 钥匙串读写异常不打断启动：返回磁盘上的版本
  }
  return settings
}

export interface WriteSettingResult {
  /** 本次保存是否因钥匙串不可用而把机密以明文落盘。 */
  plaintextFallback: boolean
}

export async function writeSetting(
  settings: AppSettings
): Promise<WriteSettingResult> {
  if (!(await keyringAvailable())) {
    await writeJsonFile(settings)
    return { plaintextFallback: true }
  }

  const toWrite = { ...settings }
  let plaintextFallback = false
  for (const field of SECRET_FIELDS) {
    const value = settings[field]
    if (value === "") {
      // 清空机密：删除钥匙串残留条目（改过认证方式时尤其需要）
      await secretDelete(field).catch(() => {})
      continue
    }
    if (await secretSet(field, value)) {
      toWrite[field] = "" // 已入串：落脱敏副本
    } else {
      plaintextFallback = true // 入串失败：保留明文并告警
    }
  }
  await writeJsonFile(toWrite)
  return { plaintextFallback }
}
