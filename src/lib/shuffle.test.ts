import { describe, expect, it } from "vitest"

import { shuffleIndices } from "./shuffle"

describe("shuffleIndices", () => {
  it.each([0, 1, 2, 3, 5, 20, 100])(
    "n=%d 时恒为 0..n-1 的排列",
    (n) => {
      for (let run = 0; run < 20; run += 1) {
        const result = shuffleIndices(n)
        expect(result).toHaveLength(n)
        expect([...result].sort((a, b) => a - b)).toEqual(
          Array.from({ length: n }, (_, i) => i)
        )
        expect(new Set(result).size).toBe(n)
      }
    }
  )
})
