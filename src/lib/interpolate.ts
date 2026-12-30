/** `{key}` 占位插值：替换模板中所有 `{key}` 为 params[key]；缺参的占位保持原样。 */
export function interpolate(
  template: string,
  params?: Record<string, string | number>
): string {
  if (!params) return template
  let s = template
  for (const [k, v] of Object.entries(params)) {
    s = s.replaceAll(`{${k}}`, String(v))
  }
  return s
}
