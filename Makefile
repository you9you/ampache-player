# Ampache Player 开发入口（参考 FluxShell：根目录 Makefile 统一构建任务，dev.md 约定命令优先用 make）。
#
# 免安装 dev 构建：本机只有 GTK/webkit 运行时库（.so.0），没有 -dev 包和 pkg-config。
# .sysdev 脚手架（pkgconf 免 root 解包 + .so 符号链接 + 合成 .pc）置于 src-tauri/target/ 下
# （对齐 FluxShell 的 xkbshim：随 cargo clean 一并清理、target/ 已 gitignore、make sysdev 幂等重建），
# 让 cargo 直接编译，详见 dev.md §7「免安装 dev 构建」。

SYSDEV := src-tauri/target/.sysdev
PKGCONF_BIN := $(CURDIR)/$(SYSDEV)/root2/usr/bin/pkgconf
PKGCONF_LIBDIR := $(CURDIR)/$(SYSDEV)/root2/usr/lib/x86_64-linux-gnu

export PKG_CONFIG := $(PKGCONF_BIN)
export PKG_CONFIG_PATH := $(CURDIR)/$(SYSDEV)/pc
export LD_LIBRARY_PATH := $(PKGCONF_LIBDIR)

# 裸跑 cargo（绕过 tauri CLI）必须手动开 custom-protocol：否则 tauri 编译进 dev 模式，
# 运行时去连 devUrl（http://localhost:5173），没有 Vite dev server 就报
# "Could not connect to localhost: Connection refused"。tauri CLI 的 dev/build 命令会
# 自动管理该 feature（见 src-tauri/Cargo.toml 的 [features]），故只在裸 cargo 目标里显式加。
CARGO_FEATURES := --features custom-protocol

.PHONY: default web sysdev build build-release run check clean-sysdev

default: build

# pkgconf 缺失时免 root 获取：Ubuntu 26.04 的 pkg-config 是过渡包（deb 里只有文档），
# 真二进制在 pkgconf-bin + libpkgconf7（libpkgconf.so.7）。
# deb 落在 $(SYSDEV)/debs/，而 dpkg-deb 各行在 make 的 cwd（项目根）执行——Makefile 每行独立
# shell、cd 不跨行，故必须写全路径，否则裸 glob 在根目录匹配不到（挪到空的 target/.sysdev 时暴露）。
$(PKGCONF_BIN):
	mkdir -p $(SYSDEV)/debs $(SYSDEV)/root2
	cd $(SYSDEV)/debs && apt-get download pkgconf-bin libpkgconf7
	dpkg-deb -x $(SYSDEV)/debs/pkgconf-bin_*.deb $(SYSDEV)/root2
	dpkg-deb -x $(SYSDEV)/debs/libpkgconf7_*.deb $(SYSDEV)/root2
	@test -x $(PKGCONF_BIN)

sysdev: $(PKGCONF_BIN)
	./scripts/sysdev-setup.sh $(CURDIR)/$(SYSDEV)

# 前端构建：dist/ 供 tauri-build 编译期嵌入。首次或前端改动后先跑这个。
web:
	pnpm build

build: sysdev
	# generate_context! 模式不监视 dist/（实测 touch dist 不触发重编）：
	# touch 强制 build script 重跑，确保前端改动后重新嵌入最新资产
	touch src-tauri/build.rs
	cd src-tauri && cargo build $(CARGO_FEATURES)

build-release: sysdev
	cd src-tauri && cargo build --release $(CARGO_FEATURES)

run: build
	DISPLAY=:0 ./src-tauri/target/debug/ampache-player

check: sysdev  ## 聚合门禁：fmt + clippy(0 警告) + test + build（FluxShell 约定）
	cd src-tauri && cargo fmt --check && cargo clippy $(CARGO_FEATURES) -- -D warnings && cargo test $(CARGO_FEATURES) && cargo build $(CARGO_FEATURES)

clean-sysdev:
	rm -rf $(SYSDEV)
