//! 播放内核：engine（tauri managed state）+ commands + state/ended/error 事件。
//!
//! 线程模型（m07 + dev.md §4.1）：下载线程（I/O）/ 解码线程（CPU）/ rodio 拉取线程 /
//! 监控线程（事件），数据全部经有界通道流动；engine 状态用 `Arc<parking_lot::Mutex>`。
//!
//! 锁序约定（防死锁）：同时持有多把锁时一律 **state → player**；
//! play/pause/volume 等方法绝不嵌套持锁（先做完再换锁）。
//!
//! 事件（dev.md §4.2）：`player://state`（~4Hz）/ `player://ended` / `player://error`。

pub mod decoder;
pub mod error;
pub mod source;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};
use parking_lot::Mutex;
use rodio::{DeviceSinkBuilder, MixerDeviceSink, Player};
use serde_json::json;
use tauri::{AppHandle, Emitter, State};

use decoder::TrackMeta;
use error::{PlayerError, Result};

/// 状态事件推送频率。
const MONITOR_INTERVAL: Duration = Duration::from_millis(250);

/// 当前加载曲目。
struct CurrentTrack {
    id: String,
    url: String,
    meta: TrackMeta,
    /// seek 基线：播放位置 = `base_offset` + `player.get_pos()`
    base_offset: Duration,
    /// 前端传入的时长（Ampache songs API 的 time 字段），探测缺时长时兜底
    fallback_duration: Option<Duration>,
}

/// engine 共享可变状态。
#[derive(Default)]
struct EngineState {
    current: Option<CurrentTrack>,
    playing: bool,
    volume: f32,
    muted: bool,
    /// 当前曲目停止标志（下载/解码共享，切歌/停止时级联中止）
    stop: Option<Arc<AtomicBool>>,
    report_tx: Option<Sender<String>>,
}

/// 播放引擎：tauri managed state；Clone 廉价（字段全 Arc）。
#[derive(Clone, Default)]
pub struct PlayerEngine {
    device: Arc<Mutex<Option<MixerDeviceSink>>>,
    player: Arc<Mutex<Option<Player>>>,
    state: Arc<Mutex<EngineState>>,
    generation: Arc<AtomicU64>,
}

/// 返回前端的状态快照。
#[derive(Debug, serde::Serialize)]
pub struct StateSnapshot {
    pub id: Option<String>,
    pub playing: bool,
    pub position: f64,
    pub duration: Option<f64>,
    pub volume: f32,
    pub muted: bool,
}

impl PlayerEngine {
    /// 状态快照（锁序：state → player）。
    pub fn snapshot(&self) -> StateSnapshot {
        let st = self.state.lock();
        let player = self.player.lock();
        let (playing, position, duration) = match (st.current.as_ref(), player.as_ref()) {
            (Some(cur), Some(p)) => (
                st.playing,
                (cur.base_offset + p.get_pos()).as_secs_f64(),
                cur.meta
                    .duration
                    .or(cur.fallback_duration)
                    .map(|d| d.as_secs_f64()),
            ),
            _ => (false, 0.0, None),
        };
        StateSnapshot {
            id: st.current.as_ref().map(|c| c.id.clone()),
            playing,
            position,
            duration,
            volume: st.volume,
            muted: st.muted,
        }
    }

    /// 惰性创建音频设备 + Player（首次 load 时）。
    fn ensure_player(&self) -> Result<()> {
        {
            let mut device = self.device.lock();
            if device.is_none() {
                *device = Some(
                    DeviceSinkBuilder::open_default_sink().map_err(PlayerError::NoAudioDevice)?,
                );
            }
        }
        let mut player = self.player.lock();
        if player.is_none() {
            let device = self.device.lock();
            let mixer = device.as_ref().expect("device 已在上方创建").mixer();
            *player = Some(Player::connect_new(mixer));
        }
        Ok(())
    }

    /// 加载并播放曲目。含探测等阻塞操作，调用方应置于 `spawn_blocking`。
    ///
    /// `skip` 为 seek 目标位置（重载 + 丢弃样本实现，dev.md §4.1 线程模型）。
    pub fn load(
        &self,
        app: &AppHandle,
        url: &str,
        id: &str,
        fallback_duration: Option<Duration>,
        skip: Option<Duration>,
    ) -> Result<StateSnapshot> {
        self.ensure_player()?;

        // 1. generation++：旧监控线程下一 tick 自行退出
        //    （命名避开 edition 2024 reserved keyword `gen`）
        let track_gen = self.generation.fetch_add(1, Ordering::SeqCst) + 1;

        // 2. 停旧曲目（锁序：state → player）：
        //    stop 标志 → 网络源 200ms 内 EOF → 解码线程退出 → 字节队列接收端 drop
        //    → 下载线程退出；player.clear() drop 旧 PcmSource
        {
            let mut st = self.state.lock();
            if let Some(stop) = st.stop.as_ref() {
                stop.store(true, Ordering::Relaxed);
            }
            if let Some(p) = self.player.lock().as_ref() {
                p.clear();
            }
            st.current = None;
            st.playing = false;
            st.stop = None;
            st.report_tx = None;
        }

        // 3. 打开字节源（远端：起下载线程；本地：直接文件），stop 全链共享
        let stop = Arc::new(AtomicBool::new(false));
        let (report_tx, report_rx) = bounded::<String>(8);
        let is_remote = url.starts_with("http://") || url.starts_with("https://");
        let media = if is_remote {
            source::open_network(url, report_tx.clone(), Arc::clone(&stop))
        } else {
            source::open_local(url)?
        };

        // 4. 探测 + 构造解码器（阻塞；已处于 spawn_blocking 上下文）
        let extension = url_extension(url);
        let (reader, audio_decoder, mut meta) = decoder::prepare(media, extension.as_deref())?;
        if meta.duration.is_none() {
            meta.duration = fallback_duration;
        }

        // 5. PCM 队列 + 解码线程
        let (pcm_tx, pcm_rx) = decoder::pcm_queue();
        let skip_samples = skip.map(|d| {
            let n = d.as_secs_f64() * f64::from(meta.sample_rate) * f64::from(meta.channels);
            // Duration 非负、样本数取整：截断与无负号均为预期行为
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let n = n.max(0.0) as usize;
            n
        });
        decoder::spawn_decode(
            reader,
            audio_decoder,
            pcm_tx,
            Arc::clone(&stop),
            report_tx.clone(),
            skip_samples.unwrap_or(0),
        );

        // 6. 入队播放（先读音量再锁 player，避免嵌套持锁）
        let base_offset = skip.unwrap_or(Duration::ZERO);
        let volume = {
            let st = self.state.lock();
            if st.muted { 0.0 } else { st.volume }
        };
        {
            let player = self.player.lock();
            let p = player.as_ref().expect("ensure_player 已创建");
            p.append(decoder::PcmSource::new(pcm_rx, meta.clone()));
            p.set_volume(volume);
            p.play();
        }

        // 7. 更新 engine 状态
        {
            let mut st = self.state.lock();
            st.current = Some(CurrentTrack {
                id: id.to_string(),
                url: url.to_string(),
                meta,
                base_offset,
                fallback_duration,
            });
            st.playing = true;
            st.stop = Some(stop);
            st.report_tx = Some(report_tx);
        }

        // 8. 监控线程：~4Hz state 事件 + ended/error 判定
        spawn_monitor(
            app.clone(),
            track_gen,
            Arc::clone(&self.generation),
            Arc::clone(&self.player),
            Arc::clone(&self.state),
            report_rx,
            id.to_string(),
        );

        Ok(self.snapshot())
    }

    pub fn play(&self) -> Result<()> {
        {
            let player = self.player.lock();
            let p = player
                .as_ref()
                .ok_or_else(|| PlayerError::Format("未加载曲目".into()))?;
            p.play();
        }
        self.state.lock().playing = true;
        Ok(())
    }

    pub fn pause(&self) -> Result<()> {
        {
            let player = self.player.lock();
            let p = player
                .as_ref()
                .ok_or_else(|| PlayerError::Format("未加载曲目".into()))?;
            p.pause();
        }
        self.state.lock().playing = false;
        Ok(())
    }

    /// 播放/暂停切换，返回切换后的 playing 状态。
    pub fn toggle(&self) -> Result<bool> {
        let playing = self.state.lock().playing;
        if playing {
            self.pause()?;
        } else {
            self.play()?;
        }
        Ok(!playing)
    }

    /// seek：以目标位置重载当前曲目（重载 + 丢弃样本，样本级精确）。
    pub fn seek(&self, app: &AppHandle, seconds: f64) -> Result<StateSnapshot> {
        let (url, id, fallback) = {
            let st = self.state.lock();
            match st.current.as_ref() {
                Some(cur) => (cur.url.clone(), cur.id.clone(), cur.fallback_duration),
                None => return Err(PlayerError::Format("未加载曲目，无法 seek".into())),
            }
        };
        self.load(
            app,
            &url,
            &id,
            fallback,
            Some(Duration::from_secs_f64(seconds.max(0.0))),
        )
    }

    pub fn set_volume(&self, v: f32) {
        let v = v.clamp(0.0, 1.0);
        {
            let mut st = self.state.lock();
            st.volume = v;
            st.muted = false;
        }
        if let Some(p) = self.player.lock().as_ref() {
            p.set_volume(v);
        }
    }

    pub fn mute(&self, on: bool) {
        {
            let mut st = self.state.lock();
            st.muted = on;
        }
        if let Some(p) = self.player.lock().as_ref() {
            let v = if on { 0.0 } else { self.state.lock().volume };
            p.set_volume(v);
        }
    }
}

/// 监控线程：周期推送 `player://state`；队列空且曾播放 → `player://ended`；
/// 下载/解码错误经 report 通道 → `player://error`。generation 变化即退出。
#[allow(clippy::too_many_arguments)]
fn spawn_monitor(
    app: AppHandle,
    track_gen: u64,
    generation: Arc<AtomicU64>,
    player: Arc<Mutex<Option<Player>>>,
    state: Arc<Mutex<EngineState>>,
    report_rx: Receiver<String>,
    id: String,
) {
    thread::spawn(move || {
        let mut errored = false;
        loop {
            if generation.load(Ordering::Relaxed) != track_gen {
                return; // 曲目已被替换/停止
            }

            // 错误上报（下载/解码线程）
            while let Ok(msg) = report_rx.try_recv() {
                errored = true;
                let _ = app.emit("player://error", json!({ "message": msg }));
            }

            // 状态快照（锁序：state → player）
            let (playing, position, duration, volume, empty) = {
                let st = state.lock();
                let p = player.lock();
                match (st.current.as_ref(), p.as_ref()) {
                    (Some(cur), Some(p)) => (
                        st.playing,
                        (cur.base_offset + p.get_pos()).as_secs_f64(),
                        cur.meta.duration.map(|d| d.as_secs_f64()),
                        st.volume,
                        p.empty(),
                    ),
                    _ => (false, 0.0, None, 0.0, true),
                }
            };

            // 自然播完：PcmSource 只在解码线程 drop 发送端后才终结，
            // 因此 empty() 为真即「源已耗尽」，无误报竞态
            if !errored && playing && empty {
                let _ = app.emit("player://ended", json!({ "id": id }));
                state.lock().playing = false;
                return;
            }

            if playing {
                let _ = app.emit(
                    "player://state",
                    json!({
                        "id": id,
                        "playing": true,
                        "position": position,
                        "duration": duration,
                        "volume": volume,
                    }),
                );
            }

            thread::sleep(MONITOR_INTERVAL);
        }
    });
}

/// 从 URL/路径提取扩展名（去 query/fragment），供 symphonia Hint 使用。
fn url_extension(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let file = path.rsplit('/').next()?;
    let ext = file.rsplit('.').next()?;
    if ext.len() < file.len() {
        Some(ext.to_string())
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// tauri commands
// ---------------------------------------------------------------------------

/// 加载并播放曲目。`duration`：前端传入的时长秒数（Ampache songs 的 time 字段）。
#[tauri::command]
pub async fn player_load(
    app: AppHandle,
    engine: State<'_, PlayerEngine>,
    url: String,
    id: String,
    duration: Option<f64>,
) -> std::result::Result<StateSnapshot, String> {
    let engine = engine.inner().clone();
    let app = app.clone();
    let fallback = duration.map(|s| Duration::from_secs_f64(s.max(0.0)));
    tauri::async_runtime::spawn_blocking(move || engine.load(&app, &url, &id, fallback, None))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn player_play(engine: State<'_, PlayerEngine>) -> std::result::Result<(), String> {
    engine.play().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn player_pause(engine: State<'_, PlayerEngine>) -> std::result::Result<(), String> {
    engine.pause().map_err(|e| e.to_string())
}

#[tauri::command]
pub fn player_toggle(engine: State<'_, PlayerEngine>) -> std::result::Result<bool, String> {
    engine.toggle().map_err(|e| e.to_string())
}

/// seek 到指定秒数（重载 + 丢弃样本实现）。
#[tauri::command]
pub async fn player_seek(
    app: AppHandle,
    engine: State<'_, PlayerEngine>,
    seconds: f64,
) -> std::result::Result<StateSnapshot, String> {
    let engine = engine.inner().clone();
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || engine.seek(&app, seconds))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub fn player_set_volume(engine: State<'_, PlayerEngine>, volume: f32) -> StateSnapshot {
    engine.set_volume(volume);
    engine.snapshot()
}

#[tauri::command]
pub fn player_mute(engine: State<'_, PlayerEngine>, on: bool) -> StateSnapshot {
    engine.mute(on);
    engine.snapshot()
}

#[tauri::command]
pub fn player_state(engine: State<'_, PlayerEngine>) -> StateSnapshot {
    engine.snapshot()
}
