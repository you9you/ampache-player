# Ampache Player

[English Document](README_en.md)

基于 [Tauri 2](https://v2.tauri.app/) 的跨平台桌面音乐播放器：连接你自己的 Ampache 服务器（如 Nextcloud Music），原生解码、边下边播整个曲库。服务器地址与凭据在应用设置中本地配置，不硬编码、不上传。

![播放器主界面](docs/screenshots/player.png)

## 功能

- ▶️ 播放 / 暂停 / 上一首 / 下一首，进度条拖动定位
- 🔀 顺序与随机播放（Fisher–Yates 洗牌）
- 🔊 音量调节 / 静音；播放、暂停、切歌、关窗均有淡入淡出
- 🔍 歌曲搜索（标题 / 艺术家 / 专辑，即时过滤）
- 🌐 中英双语界面
- ⚙️ 设置本地持久化
- 📥 边下边播：流式缓冲，无需等待整曲下载

## 音频格式

原生解码（[Symphonia](https://github.com/pdeljanov/Symphonia)）支持 **FLAC / MP3 / WAV / OGG (Vorbis)**。
Monkey's Audio（`.ape`）、M4A/AAC 等暂不支持。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面壳 | Tauri 2 |
| 前端 | React 19 + TypeScript + Tailwind 4 + Base UI |
| 后端 | Rust：Symphonia 解码 + rodio 音频输出 + reqwest 流式下载 |

## 测试环境

已在下列服务端实测通过（认证、流式播放、HTTP Range 均正常）：

- nextcloud music **3.2.1**（Ampache JSON API **6.8.0**）

## 开发

```bash
make check   # 聚合门禁：fmt + clippy(0 警告) + test + build
make build   # 构建 debug 二进制
make run     # 运行（Linux 需 DISPLAY=:0）
make web     # 仅构建前端 dist
```

Linux 下若缺少 GTK/WebKit 的 `-dev` 包与 pkg-config，`make` 会自动搭建一套免 root 的链接脚手架（置于 `src-tauri/target/` 下，随 `cargo clean` 清理）完成编译。Windows / macOS 用各自工具链正常构建即可。

## 许可证

[MIT](LICENSE)