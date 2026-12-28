import * as React from "react"
import { cn } from "cn"

/** 原生 range 滑杆（accent-color 跟随主题色）：进度条与音量条共用。 */
function Slider({ className, ...props }: React.ComponentProps<"input">) {
  return (
    <input
      type="range"
      data-slot="slider"
      className={cn("h-4 w-full cursor-pointer accent-primary", className)}
      {...props}
    />
  )
}

export { Slider }