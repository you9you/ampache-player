//! Windows SMTC 服务端：向系统注册为播放器（`MediaPlayer` 的 SMTC 会话），
//! 媒体键 / 通知中心控制经 `ButtonPressed` 事件路由到前端 state 层。
//!
//! 专用 STA 线程 + `PeekMessage` 消息泵：WinRT 事件投递依赖 STA 消息循环。
//! 轮询（500ms）把引擎快照 + 前端推送的元信息（`PlayerEngine::mpris_meta`）
//! 同步到 SMTC（`PlaybackStatus` / `DisplayUpdater` / 时间轴）。
//! 传输动作复用 `mpris://action` / `mpris://seek` 事件，前端无需改动。

use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter};
use windows::{
    Foundation::{TypedEventHandler, Uri},
    Media::Playback::MediaPlayer,
    Media::{
        MediaPlaybackAutoRepeatMode, MediaPlaybackStatus, MediaPlaybackType,
        SystemMediaTransportControls, SystemMediaTransportControlsButton,
        SystemMediaTransportControlsButtonPressedEventArgs,
        SystemMediaTransportControlsTimelineProperties,
    },
    Storage::Streams::RandomAccessStreamReference,
    Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx},
        UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        },
    },
    core::{HSTRING, InRef, Result},
};
use windows_time::TimeSpan;

use super::{MprisMeta, PlayerEngine};

// windows 0.101 的绑定只生成了前 10 个按钮常量，PlayPause / SkipForward /
// SkipBackward 按 WinRT 规范数值补齐（枚举是透明的 i32 包装）。
const BTN_PLAY_PAUSE: SystemMediaTransportControlsButton = SystemMediaTransportControlsButton(10);
const BTN_SKIP_FORWARD: SystemMediaTransportControlsButton = SystemMediaTransportControlsButton(12);
const BTN_SKIP_BACKWARD: SystemMediaTransportControlsButton =
    SystemMediaTransportControlsButton(13);

/// 启动 SMTC 线程（应在应用 setup 时调用一次）。
pub fn start(app: AppHandle, engine: PlayerEngine) {
    std::thread::Builder::new()
        .name("smtc".into())
        .spawn(move || run(&app, &engine))
        .expect("启动 SMTC 线程失败");
}

// SAFETY: 本函数整体工作于 Win32/COM 的 FFI 边界（COM 初始化 + 消息泵），
// 不变量见各 unsafe 块内的 SAFETY 注释；crate 顶层 unsafe_code=warn
// 对此模块不适用，故在此显式放行。
#[allow(unsafe_code)]
fn run(app: &AppHandle, engine: &PlayerEngine) {
    // SAFETY: 当前线程独占 STA；CoInitializeEx 返回值忽略
    // （RPC_E_CHANGED_MODE 表示线程已初始化为 STA，等价于成功）。
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let player = match MediaPlayer::new() {
        Ok(player) => player,
        Err(e) => {
            eprintln!("SMTC: MediaPlayer 创建失败: {e}");
            return;
        }
    };
    let controls = match player.SystemMediaTransportControls() {
        Ok(controls) => controls,
        Err(e) => {
            eprintln!("SMTC: 获取 SMTC 失败: {e}");
            return;
        }
    };
    for enable in [
        controls.SetIsEnabled(true),
        controls.SetIsPlayEnabled(true),
        controls.SetIsPauseEnabled(true),
        controls.SetIsNextEnabled(true),
        controls.SetIsPreviousEnabled(true),
        controls.SetIsStopEnabled(true),
        controls.SetIsFastForwardEnabled(true),
        controls.SetIsRewindEnabled(true),
    ] {
        if let Err(e) = enable {
            eprintln!("SMTC: 启用按钮失败: {e}");
        }
    }

    let handler_app = app.clone();
    let handler_engine = engine.clone();
    if let Err(e) = controls.ButtonPressed(&TypedEventHandler::new(
        move |_sender: InRef<'_, SystemMediaTransportControls>,
              args: InRef<'_, SystemMediaTransportControlsButtonPressedEventArgs>| {
            if let Ok(args) = args.ok()
                && let Ok(button) = args.Button()
            {
                on_button(&handler_app, &handler_engine, button);
            }
            Ok(())
        },
    )) {
        eprintln!("SMTC: 注册 ButtonPressed 失败: {e}");
        return;
    }
    eprintln!("SMTC: 已注册为系统播放器");

    let mut state = SyncState::default();
    let mut last_sync = Instant::now();
    let mut msg = MSG::default();
    loop {
        // SAFETY: 消息泵：投递 WinRT 事件并处理窗口消息。
        unsafe {
            while PeekMessageW(&raw mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                let _ = TranslateMessage(&raw const msg);
                DispatchMessageW(&raw const msg);
            }
        }
        if last_sync.elapsed() >= Duration::from_millis(500) {
            last_sync = Instant::now();
            sync(&controls, engine, &mut state);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// 按钮事件 → 前端通道（与 MPRIS 共用同一组事件）。
fn on_button(app: &AppHandle, engine: &PlayerEngine, button: SystemMediaTransportControlsButton) {
    match button {
        SystemMediaTransportControlsButton::Play => {
            let _ = app.emit("mpris://action", "play");
        }
        SystemMediaTransportControlsButton::Pause => {
            let _ = app.emit("mpris://action", "pause");
        }
        BTN_PLAY_PAUSE => {
            let _ = app.emit("mpris://action", "playpause");
        }
        SystemMediaTransportControlsButton::Next => {
            let _ = app.emit("mpris://action", "next");
        }
        SystemMediaTransportControlsButton::Previous => {
            let _ = app.emit("mpris://action", "previous");
        }
        SystemMediaTransportControlsButton::Stop => {
            let _ = app.emit("mpris://action", "stop");
        }
        SystemMediaTransportControlsButton::FastForward | BTN_SKIP_FORWARD => {
            let target = (engine.snapshot().position + 10.0).max(0.0);
            let _ = app.emit("mpris://seek", target);
        }
        SystemMediaTransportControlsButton::Rewind | BTN_SKIP_BACKWARD => {
            let target = (engine.snapshot().position - 10.0).max(0.0);
            let _ = app.emit("mpris://seek", target);
        }
        _ => {}
    }
}

/// 上次同步过的 SMTC 状态（去重，避免无谓的 Update 调用）。
#[derive(Default)]
struct SyncState {
    status: Option<MediaPlaybackStatus>,
    meta_sig: Option<String>,
    timeline: Option<(u64, u64)>,
}

fn sync(controls: &SystemMediaTransportControls, engine: &PlayerEngine, state: &mut SyncState) {
    let snap = engine.snapshot();
    let meta = engine.mpris_meta.lock().clone();

    let status = if snap.playing {
        MediaPlaybackStatus::Playing
    } else if snap.id.is_some() {
        MediaPlaybackStatus::Paused
    } else {
        MediaPlaybackStatus::Stopped
    };
    if state.status != Some(status) {
        let _ = controls.SetPlaybackStatus(status);
        state.status = Some(status);
    }
    let _ = controls.SetAutoRepeatMode(if meta.repeat_all {
        MediaPlaybackAutoRepeatMode::List
    } else {
        MediaPlaybackAutoRepeatMode::None
    });
    let _ = controls.SetShuffleEnabled(meta.shuffle);

    let sig = format!(
        "{}|{}|{}|{}|{}|{}|{}|{}",
        meta.id.as_deref().unwrap_or_default(),
        meta.title.as_deref().unwrap_or_default(),
        meta.artist.as_deref().unwrap_or_default(),
        meta.album.as_deref().unwrap_or_default(),
        meta.art_url.as_deref().unwrap_or_default(),
        meta.length_secs.unwrap_or(0.0),
        meta.repeat_all,
        meta.shuffle,
    );
    if state.meta_sig.as_deref() != Some(sig.as_str()) {
        state.meta_sig = Some(sig);
        let _ = update_display(controls, &meta);
    }

    if snap.id.is_some() {
        // f64 → u64：秒数向下取整，时间轴按整秒更新即可
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let timeline = (snap.position as u64, snap.duration.unwrap_or(0.0) as u64);
        if state.timeline != Some(timeline) {
            state.timeline = Some(timeline);
            let _ = update_timeline(
                controls,
                Duration::from_secs(timeline.0),
                Duration::from_secs(timeline.1),
            );
        }
    }
}

fn update_display(controls: &SystemMediaTransportControls, meta: &MprisMeta) -> Result<()> {
    let updater = controls.DisplayUpdater()?;
    updater.SetType(MediaPlaybackType::Music)?;
    let music = updater.MusicProperties()?;
    music.SetTitle(&HSTRING::from(meta.title.clone().unwrap_or_default()))?;
    music.SetArtist(&HSTRING::from(meta.artist.clone().unwrap_or_default()))?;
    music.SetAlbumTitle(&HSTRING::from(meta.album.clone().unwrap_or_default()))?;
    if let Some(art) = meta.art_url.as_deref().filter(|s| !s.is_empty())
        && let Ok(uri) = Uri::CreateUri(&HSTRING::from(art))
        && let Ok(reference) = RandomAccessStreamReference::CreateFromUri(&uri)
    {
        let _ = updater.SetThumbnail(&reference);
    }
    updater.Update()?;
    Ok(())
}

fn update_timeline(
    controls: &SystemMediaTransportControls,
    position: Duration,
    duration: Duration,
) -> Result<()> {
    let timeline = SystemMediaTransportControlsTimelineProperties::new()?;
    timeline.SetStartTime(time_span(Duration::ZERO))?;
    timeline.SetEndTime(time_span(duration))?;
    timeline.SetPosition(time_span(position))?;
    timeline.SetMinSeekTime(time_span(Duration::ZERO))?;
    timeline.SetMaxSeekTime(time_span(duration))?;
    controls.UpdateTimelineProperties(&timeline)?;
    Ok(())
}

/// `Duration` → `WinRT` `TimeSpan`（100ns 刻度）。
fn time_span(duration: Duration) -> TimeSpan {
    // i128 → i64：时长 ≤ 数小时（≤ ~10^13），远小于 i64 上限
    #[allow(clippy::cast_possible_truncation)]
    TimeSpan {
        duration: (duration.as_nanos() / 100) as i64,
    }
}
