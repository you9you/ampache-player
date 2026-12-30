import { describe, expect, it } from "vitest"

import {
  applySecrets,
  defaultSettings,
  mergeSettings,
  redactSecrets,
} from "./settings-merge"

describe("mergeSettings", () => {
  it("空对象补齐全部默认值（含 repeatAll 默认 true）", () => {
    expect(mergeSettings({})).toEqual(defaultSettings)
    expect(mergeSettings({}).repeatAll).toBe(true)
  })

  it("非法输入回退默认值", () => {
    for (const bad of [undefined, null, 42, "x", true, [], ["en"]]) {
      expect(mergeSettings(bad)).toEqual(defaultSettings)
    }
  })

  it("缺字段补默认，其余字段保留", () => {
    const merged = mergeSettings({ language: "zh-CN" })
    expect(merged.language).toBe("zh-CN")
    expect(merged.ampacheURL).toBe("")
    expect(merged.repeatAll).toBe(true)
    expect(merged.volume).toBe(1)
  })

  it("覆盖值生效", () => {
    const merged = mergeSettings({
      language: "zh-CN",
      ampacheURL: "https://example.com",
      ampacheUsername: "u",
      randomizer: true,
      repeatAll: false,
      volume: 0.5,
    })
    expect(merged).toEqual({
      ...defaultSettings,
      language: "zh-CN",
      ampacheURL: "https://example.com",
      ampacheUsername: "u",
      randomizer: true,
      repeatAll: false,
      volume: 0.5,
    })
  })

  it("每次返回新对象，不污染默认值", () => {
    const a = mergeSettings({ language: "zh-CN" })
    a.language = "en"
    expect(defaultSettings.language).toBe("en")
    expect(mergeSettings({}).language).toBe("en")
  })
})

describe("redactSecrets / applySecrets", () => {
  const withSecrets: typeof defaultSettings = {
    ...defaultSettings,
    ampacheURL: "https://example.com",
    ampacheUsername: "u",
    ampachePassword: "pw",
    ampacheApiKey: "ak",
  }

  it("redactSecrets 清空两机密字段，其余保留且不修改原对象", () => {
    const redacted = redactSecrets(withSecrets)
    expect(redacted.ampachePassword).toBe("")
    expect(redacted.ampacheApiKey).toBe("")
    expect(redacted.ampacheURL).toBe("https://example.com")
    expect(withSecrets.ampachePassword).toBe("pw")
  })

  it("applySecrets 回填非空机密", () => {
    const filled = applySecrets(
      { ...withSecrets, ampachePassword: "", ampacheApiKey: "" },
      { ampachePassword: "pw2", ampacheApiKey: "ak2" }
    )
    expect(filled.ampachePassword).toBe("pw2")
    expect(filled.ampacheApiKey).toBe("ak2")
  })

  it("applySecrets 忽略 null / undefined / 空串，保留原值", () => {
    const filled = applySecrets(withSecrets, {
      ampachePassword: null,
      ampacheApiKey: "",
    })
    expect(filled.ampachePassword).toBe("pw")
    expect(filled.ampacheApiKey).toBe("ak")
    const filled2 = applySecrets(withSecrets, {})
    expect(filled2).toEqual(withSecrets)
  })
})
