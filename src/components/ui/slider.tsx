import * as React from "react"
import { cn } from "cn"

/** 自定义 range 滑杆：WebKit 渐变填充（--fill 百分比）+ Firefox progress，
 *  thumb 居中于轨道端点、完整覆盖轨道末端，避免满格时轨道露色。
 *  伪元素样式见 index.css 的 input[type="range"] 规则。 */
function Slider({
  className,
  value,
  min,
  max,
  style,
  ...props
}: React.ComponentProps<"input">) {
  const lo = Number(min ?? 0)
  const hi = Number(max ?? 1)
  const fill =
    hi > lo
      ? Math.min(100, Math.max(0, ((Number(value ?? lo) - lo) / (hi - lo)) * 100))
      : 0
  return (
    <input
      type="range"
      data-slot="slider"
      className={cn("h-5 w-full cursor-pointer", className)}
      style={{ ...style, "--fill": `${fill}%` } as React.CSSProperties}
      value={value}
      min={min}
      max={max}
      {...props}
    />
  )
}

export { Slider }
