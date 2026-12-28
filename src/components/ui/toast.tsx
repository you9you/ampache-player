/** 轻量 toast：右上角弹出、自动消失、数量上限防级联刷屏。
 *
 *  自绘而非 Base UI Toast——后者的 createToastManager 值未从包主入口导出、
 *  接线繁琐；这里用 context + 固定定位容器，风格贴合项目设计令牌。
 *  用法：ToastProvider 包裹应用（需在 AppStateProvider 之上），
 *  组件内 useToast().notify({ title, description, kind })。
 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react"

import { cn } from "@/lib/utils"

export type ToastKind = "error" | "info" | "success"

export interface ToastOptions {
  title?: string
  description?: string
  kind?: ToastKind
  /** 自动消失毫秒数；缺省 error 6000、其余 4000。 */
  timeout?: number
}

interface ToastItem {
  id: number
  kind: ToastKind
  title?: string
  description?: string
}

interface ToastApi {
  notify: (options: ToastOptions) => void
}

const ToastContext = createContext<ToastApi | null>(null)

/** 同屏最多保留的 toast 数（级联失败时防刷屏）。 */
const MAX_VISIBLE = 4

let seq = 0

export function ToastProvider({ children }: { children: ReactNode }) {
  const [items, setItems] = useState<ToastItem[]>([])
  const timers = useRef(new Map<number, ReturnType<typeof setTimeout>>())

  const dismiss = useCallback((id: number) => {
    setItems((prev) => prev.filter((item) => item.id !== id))
    const timer = timers.current.get(id)
    if (timer !== undefined) {
      clearTimeout(timer)
      timers.current.delete(id)
    }
  }, [])

  const notify = useCallback(
    (options: ToastOptions) => {
      const id = ++seq
      const kind = options.kind ?? "error"
      setItems((prev) => {
        const next = [
          ...prev,
          { id, kind, title: options.title, description: options.description },
        ]
        return next.length > MAX_VISIBLE ? next.slice(next.length - MAX_VISIBLE) : next
      })
      const timeout = options.timeout ?? (kind === "error" ? 6000 : 4000)
      timers.current.set(id, setTimeout(() => dismiss(id), timeout))
    },
    [dismiss]
  )

  const api = useMemo(() => ({ notify }), [notify])

  // 卸载时清掉所有未触发的定时器
  useEffect(() => {
    const map = timers.current
    return () => {
      map.forEach((timer) => clearTimeout(timer))
      map.clear()
    }
  }, [])

  return (
    <ToastContext.Provider value={api}>
      {children}
      <div
        className="pointer-events-none fixed top-4 right-4 z-50 flex w-80 max-w-[calc(100vw-2rem)] flex-col gap-2"
        role="status"
        aria-live="polite"
      >
        {items.map((item) => (
          <div
            key={item.id}
            className={cn(
              "pointer-events-auto rounded-lg border px-4 py-3 text-sm shadow-lg",
              item.kind === "error" &&
                "border-destructive/30 bg-destructive/10 text-destructive",
              item.kind === "success" &&
                "border-emerald-600/30 bg-emerald-500/10 text-emerald-700 dark:text-emerald-400",
              item.kind === "info" && "border-border bg-card text-card-foreground"
            )}
          >
            <div className="flex items-start gap-2">
              <div className="min-w-0 flex-1">
                {item.title && <div className="font-medium">{item.title}</div>}
                {item.description && (
                  <div className="mt-0.5 text-xs break-words opacity-90">
                    {item.description}
                  </div>
                )}
              </div>
              <button
                type="button"
                aria-label="close"
                className="shrink-0 opacity-60 transition-opacity hover:opacity-100"
                onClick={() => dismiss(item.id)}
              >
                ×
              </button>
            </div>
          </div>
        ))}
      </div>
    </ToastContext.Provider>
  )
}

export function useToast(): ToastApi {
  const ctx = useContext(ToastContext)
  if (!ctx) {
    throw new Error("useToast must be used within ToastProvider")
  }
  return ctx
}