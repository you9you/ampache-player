# Ampache Player

[中文文档](README.md)

A cross-platform desktop music player built with [Tauri 2](https://v2.tauri.app/): connect to your own Ampache server (e.g. Nextcloud Music) and play your whole library with native decoding and streaming. The server URL and credentials are configured locally in the app settings — nothing is hardcoded or uploaded.

## Features

- ▶️ Play / pause / previous / next, with a draggable seek bar
- 🔀 Sequential and shuffle playback (Fisher–Yates)
- 🔊 Volume / mute; fade in/out on play, pause, track switch and window close
- 🔍 Song search (title / artist / album, live filtering)
- 🌐 English and Chinese interfaces
- ⚙️ Local settings persistence
- 📥 Streams while it downloads — no need to wait for a full track

## Audio formats

Native decoding via [Symphonia](https://github.com/pdeljanov/Symphonia) supports **FLAC / MP3 / WAV / OGG (Vorbis)**.
Monkey's Audio (`.ape`), M4A/AAC and others are not supported yet.

## Tech stack

| Layer | Tech |
| --- | --- |
| Desktop shell | Tauri 2 |
| Frontend | React 19 + TypeScript + Tailwind 4 + Base UI |
| Backend | Rust: Symphonia decoding + rodio audio output + reqwest streaming |

## Test environment

Verified against the following server (auth, streaming and HTTP Range all work):

- nextcloud music **3.2.1** (Ampache JSON API **6.8.0**)

## Development

```bash
make check   # aggregate gate: fmt + clippy(0 warnings) + test + build
make build   # build the debug binary
make run     # run (needs DISPLAY=:0 on Linux)
make web     # build the frontend dist only
```

On Linux, if the GTK/WebKit `-dev` packages and pkg-config are missing, `make` automatically sets up a root-free linking scaffold (under `src-tauri/target/`, cleared by `cargo clean`) so the build succeeds. Windows / macOS build normally with their own toolchains.

## License

[MIT](LICENSE)