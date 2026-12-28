#!/bin/bash
# 免安装 sysdev 脚手架：运行时 .so.0 符号链接 + 合成 .pc 喂给 pkgconf，绕过 -dev 包安装。
# 参考 FluxShell 的 xkbshim 思路（系统只有运行时库时用符号链接补齐链接用 .so）。
#
# 用法：scripts/sysdev-setup.sh [sysdev目录]（默认 <项目根>/src-tauri/target/.sysdev）
# 由根 Makefile 的 sysdev 目标调用（显式传入路径）；置于 target/ 下随 cargo clean 清理、自动 gitignore。
set -u
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
SYSDEV="${1:-$ROOT/src-tauri/target/.sysdev}"
LIBDIR="$SYSDEV/lib"
PCDIR="$SYSDEV/pc"
mkdir -p "$LIBDIR" "$PCDIR"

# 为 -l<库> 建 lib<库>.so -> /usr/lib/x86_64-linux-gnu/lib<库>.so.N 符号链接
link_lib() {
  local real
  real=$(ls /usr/lib/x86_64-linux-gnu/lib$1.so.[0-9]* 2>/dev/null | head -1)
  if [ -n "$real" ]; then
    ln -sf "$(readlink -f "$real")" "$LIBDIR/lib$1.so"
  else
    echo "WARN: 缺运行时库 lib$1.so.*" >&2
  fi
}

# 模块名|版本|-l库名
# 版本取 dpkg 实测运行时版本（Ubuntu 26.04 resolute），远超各 *-sys crate 的
# system-deps 最低门槛（如 glib-sys 要求 glib-2.0>=2.56，实际 2.88.0；
# webkit2gtk-sys 要求 >=2.4，实际 2.52.6）。pkg-config 只比对 .pc 里的 Version
# 字符串，不探测真实库，故声明运行时版本即可全数通过。
while IFS='|' read -r mod ver lib; do
  [ -z "$mod" ] && continue
  printf 'Name: %s\nDescription: sysdev scaffold for %s\nVersion: %s\nLibs: -L%s -l%s\nCflags:\n' \
    "$mod" "$mod" "$ver" "$LIBDIR" "$lib" > "$PCDIR/$mod.pc"
  link_lib "$lib"
done <<'PCS'
glib-2.0|2.88.0|glib-2.0
gobject-2.0|2.88.0|gobject-2.0
gio-2.0|2.88.0|gio-2.0
gmodule-2.0|2.88.0|gmodule-2.0
gtk+-3.0|3.24.52|gtk-3
gdk-3.0|3.24.52|gdk-3
gdk-x11-3.0|3.24.52|gdk-3
gdk-wayland-3.0|3.24.52|gdk-3
gdk-pixbuf-2.0|2.44.5|gdk_pixbuf-2.0
pango|1.57.0|pango-1.0
atk|2.60.4|atk-1.0
cairo|1.18.4|cairo
cairo-gobject|1.18.4|cairo-gobject
webkit2gtk-4.1|2.52.6|webkit2gtk-4.1
javascriptcoregtk-4.1|2.52.6|javascriptcoregtk-4.1
libsoup-3.0|3.6.6|soup-3.0
dbus-1|1.16.2|dbus-1
appindicator3|0.1|appindicator3
wayland-client|1.24.0|wayland-client
wayland-cursor|1.24.0|wayland-cursor
wayland-egl|1.24.0|wayland-egl
xkbcommon|1.13.1|xkbcommon
PCS

# openssl 兜底（reqwest 默认 feature 走 native-tls 时会探测）
for l in ssl crypto; do link_lib "$l"; done
printf 'Name: openssl\nDescription: sysdev scaffold\nVersion: 3.0.0\nLibs: -L%s -lssl -lcrypto\nCflags:\n' \
  "$LIBDIR" > "$PCDIR/openssl.pc"

echo "sysdev 脚手架就绪：$(ls "$PCDIR" | wc -l) 个 .pc，$(ls "$LIBDIR" | wc -l) 个 .so 链接（$SYSDEV）"