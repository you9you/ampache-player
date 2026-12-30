import { describe, expect, it } from "vitest"

import { defaultSettings, mergeSettings } from "./settings-merge"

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
