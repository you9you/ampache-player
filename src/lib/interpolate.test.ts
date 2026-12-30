import { describe, expect, it } from "vitest"

import { interpolate } from "./interpolate"

describe("interpolate", () => {
  it("替换单个与多个占位，数值转字符串", () => {
    expect(interpolate("{size} songs", { size: 42 })).toBe("42 songs")
    expect(interpolate("{size} / {total} songs", { size: 3, total: 10 })).toBe(
      "3 / 10 songs"
    )
  })

  it("同一占位多次出现全部替换", () => {
    expect(interpolate("{k}-{k}", { k: "x" })).toBe("x-x")
  })

  it("缺参时占位保持原样", () => {
    expect(interpolate("{size} songs", {})).toBe("{size} songs")
    expect(interpolate("{a} and {b}", { a: 1 })).toBe("1 and {b}")
    expect(interpolate("{size} songs")).toBe("{size} songs")
  })

  it("无占位时原样返回", () => {
    expect(interpolate("plain", { size: 1 })).toBe("plain")
  })
})
