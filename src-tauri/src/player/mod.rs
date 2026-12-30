//! 播放内核：engine（tauri managed state）+ commands + state/ended/error 事件。
//!
//! 线程模型（m07 + dev.md §4.1）：下载线程（I/O）/ 解码线程（CPU）/ rodio 拉取线程 /
//! 监控线程（事件），数据全部经有界通道流动；engine 状态用 `Arc<parking_lot::Mutex>`。
//!
//! 锁序约定（防死锁）：全局一律 **state → player → device**；
//! 只有 `snapshot`/`load` 嵌套 state→player、`ensure_player` 嵌套 player→device，
//! 其余方法单锁换锁，绝不出现 player→state 或 device→player 的反序嵌套。
//!
//! 事件（dev.md §4.2）：`player://state`（~4Hz）/ `player://ended` / `player://error`。

pub mod decoder;
pub mod error;
#[cfg(target_os = "linux")]
pub mod mpris;
#[cfg(target_os = "windows")]
pub mod smtc;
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

/// 淡入时长：播放/恢复时把音量从当前值线性升到目标。
const FADE_IN: Duration = Duration::from_millis(600);
/// 淡出时长：暂停/关闭应用时把音量从当前值线性降到 0。
const FADE_OUT: Duration = Duration::from_millis(600);
/// 切歌淡出时长：停旧曲前把音量线性降到 0，避免 `clear()` 硬切爆音。
const FADE_OUT_SWITCH: Duration = Duration::from_millis(250);
/// 音量渐变步进（各渐变线程共用）。
const FADE_STEP: Duration = Duration::from_millis(30);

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
struct EngineState {
    current: Option<CurrentTrack>,
    playing: bool,
    volume: f32,
    muted: bool,
    /// 当前曲目停止标志（下载/解码共享，切歌/停止时级联中止）
    stop: Option<Arc<AtomicBool>>,
    report_tx: Option<Sender<String>>,
}

impl Default for EngineState {
    fn default() -> Self {
        Self {
            current: None,
            playing: false,
            // 默认满音量：derive(Default) 的 f32=0.0 会让首次播放音量条归零且无声
            volume: 1.0,
            muted: false,
            stop: None,
            report_tx: None,
        }
    }
}

/// MPRIS 展示元信息（Linux 桌面环境）：曲目名/艺人/专辑/封面/时长 + 播放模式。
/// 引擎本身不持有曲目展示信息，由前端在切歌/改模式时经
/// `player_set_playback_meta` 推送（见 `player::mpris`）。
#[derive(Debug, Default, Clone)]
pub struct MprisMeta {
    pub id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub art_url: Option<String>,
    pub length_secs: Option<f64>,
    pub repeat_all: bool,
    pub shuffle: bool,
}

/// 播放引擎：tauri managed state；Clone 廉价（字段全 Arc）。
#[derive(Clone, Default)]
pub struct PlayerEngine {
    device: Arc<Mutex<Option<MixerDeviceSink>>>,
    player: Arc<Mutex<Option<Player>>>,
    state: Arc<Mutex<EngineState>>,
    generation: Arc<AtomicU64>,
    /// 播控渐变代数：play/pause/load 各自增，用于中止过时的渐变线程
    /// （如暂停淡出中途用户恢复播放，旧淡出线程不得再执行 pause）。
    fade_gen: Arc<AtomicU64>,
    /// MPRIS 展示元信息（前端推送；仅 Linux 的 MPRIS 服务端读取）。
    pub(crate) mpris_meta: Arc<Mutex<MprisMeta>>,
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
    ///
    /// 锁序固定 `player → device`（`mixer()` 返回借用，必须持 device 锁
    /// 完成 `connect_new`；全 crate 唯一嵌套组合，其余路径只单锁）。
    fn ensure_player(&self) -> Result<()> {
        let mut player = self.player.lock();
        if player.is_some() {
            return Ok(());
        }
        let mut device = self.device.lock();
        if device.is_none() {
            *device =
                Some(DeviceSinkBuilder::open_default_sink().map_err(PlayerError::NoAudioDevice)?);
        }
        let mixer = device.as_ref().expect("device 已在上方创建").mixer();
        *player = Some(Player::connect_new(mixer));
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
        // 0. 中止过时的播放/暂停渐变线程 + 切歌淡出：仅当换曲时淡出
        //    （seek 是同曲重载，不淡保持干脆）；250ms 阻塞发生在 spawn_blocking 上下文
        self.fade_gen.fetch_add(1, Ordering::SeqCst);
        let same_track = {
            let st = self.state.lock();
            st.current
                .as_ref()
                .is_some_and(|cur| cur.id == id && cur.url == url)
        };
        if !same_track {
            self.fade_out_switch();
        }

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
            // 不清空 st.current：重载期间 seek 仍需读到曲目信息（清空会导致
            // 加载窗口内 seek 返回「未加载曲目」）；新曲目在 step 7 覆盖。
            // playing 先置 false（旧监控线程已随 generation 退出，不再上报）。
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
        let skip_samples = skip.map(|d| seek_skip_samples(d, meta.sample_rate, meta.channels));
        decoder::spawn_decode(
            reader,
            audio_decoder,
            pcm_tx,
            Arc::clone(&stop),
            report_tx.clone(),
            skip_samples.unwrap_or(0),
        );

        // 6. 入队播放：新曲直接以目标音量起播（不淡入——渐变只服务播控动作）
        let base_offset = skip.unwrap_or(Duration::ZERO);
        let volume = {
            let st = self.state.lock();
            if st.muted { 0.0 } else { st.volume }
        };
        // 预取首块再入队：seek 的丢弃阶段 PCM 队列会空置一段时间，若先
        // append + play，rodio 音频线程会阻塞在 PcmSource::next() 的 recv()
        // 上 → 声卡缓冲抽干触发 underrun。先等到第一块真实样本（丢弃完成）
        // 再 append + play，音频线程起手即有数据，get_pos 也只数真实样本。
        let first = pcm_rx.recv().ok();
        // 等首块期间若又有新 load（generation 变），本次已被取代：
        // 停掉孤儿解码线程并放弃入队，避免竞态双 append
        if self.generation.load(Ordering::SeqCst) != track_gen {
            stop.store(true, Ordering::Relaxed);
            return Ok(self.snapshot());
        }
        let mut source = decoder::PcmSource::new(pcm_rx, meta.clone());
        if let Some(chunk) = first {
            source.preload(chunk);
        }
        {
            let player = self.player.lock();
            let p = player.as_ref().expect("ensure_player 已创建");
            p.append(source);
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
        // 恢复淡入：从当前音量升到目标（`FADE_IN`）；`fade_gen` 中止过时渐变线程
        let my_gen = self.fade_gen.fetch_add(1, Ordering::SeqCst) + 1;
        spawn_play_fade_in(
            Arc::clone(&self.player),
            Arc::clone(&self.state),
            Arc::clone(&self.fade_gen),
            my_gen,
        );
        Ok(())
    }

    pub fn pause(&self) -> Result<()> {
        {
            let player = self.player.lock();
            if player.as_ref().is_none() {
                return Err(PlayerError::Format("未加载曲目".into()));
            }
        }
        // 先置暂停标记（前端即时响应），淡出线程把音量降到 0 后才真正 pause；
        // `fade_gen` 保证用户中途恢复时中止本次淡出（不再执行 pause）
        self.state.lock().playing = false;
        let my_gen = self.fade_gen.fetch_add(1, Ordering::SeqCst) + 1;
        spawn_pause_fade_out(Arc::clone(&self.player), Arc::clone(&self.fade_gen), my_gen);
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
        // 单次持 state 锁算出目标音量，再换 player 锁——绝不 player → state
        // 嵌套（与 snapshot 的 state → player 锁序冲突会死锁）
        let v = {
            let mut st = self.state.lock();
            st.muted = on;
            if on { 0.0 } else { st.volume }
        };
        if let Some(p) = self.player.lock().as_ref() {
            p.set_volume(v);
        }
    }

    /// 切歌淡出：停旧曲前把其**实际**音量线性降到 0。以 `Player::volume()`
    /// （当前生效值）为起点，即使淡入进行中也从当前值平滑续降，避免
    /// `clear()` 硬切爆音。仅旧曲在播放时有意义；已为 0（静音）直接跳过。
    fn fade_out_switch(&self) {
        if !self.state.lock().playing {
            return;
        }
        let from = match self.player.lock().as_ref() {
            Some(p) => p.volume(),
            None => return,
        };
        if from <= f32::EPSILON {
            return;
        }
        // u128 → u32：分子分母均为编译期常量（250/30），不会截断
        #[allow(clippy::cast_possible_truncation)]
        let steps = (FADE_OUT_SWITCH.as_millis() / FADE_STEP.as_millis()).max(1) as u32;
        for i in 1..=steps {
            thread::sleep(FADE_STEP);
            let v = lerp_volume(from, 0.0, i, steps);
            if let Some(p) = self.player.lock().as_ref() {
                p.set_volume(v);
            }
        }
    }

    /// 关闭淡出：应用退出前把当前实际音量线性降到 0（`FADE_OUT`），
    /// 使直接关闭窗口时声音平滑淡出而非硬切。阻塞调用，须在后台线程执行。
    /// 暂停/恢复淡出进行中关窗时先中止过时渐变线程，避免两线程并行写音量。
    pub fn fade_out_close(&self) {
        self.fade_gen.fetch_add(1, Ordering::SeqCst);
        let from = match self.player.lock().as_ref() {
            Some(p) => p.volume(),
            None => return,
        };
        if from <= f32::EPSILON {
            return;
        }
        // u128 → u32：分子分母均为编译期常量（600/30），不会截断
        #[allow(clippy::cast_possible_truncation)]
        let steps = (FADE_OUT.as_millis() / FADE_STEP.as_millis()).max(1) as u32;
        for i in 1..=steps {
            thread::sleep(FADE_STEP);
            let v = lerp_volume(from, 0.0, i, steps);
            if let Some(p) = self.player.lock().as_ref() {
                p.set_volume(v);
            }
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

/// 恢复淡入线程：播放时把音量从当前值线性升到目标（`FADE_IN` 内完成）。
/// 每步实时读目标音量（muted 则为 0），渐变途中用户调音量/静音即时生效；
/// `fade_gen` 变化（用户暂停/切歌）即退出。
fn spawn_play_fade_in(
    player: Arc<Mutex<Option<Player>>>,
    state: Arc<Mutex<EngineState>>,
    fade_gen: Arc<AtomicU64>,
    my_gen: u64,
) {
    thread::spawn(move || {
        // u128 → u32：分子分母均为编译期常量（600/30），不会截断
        #[allow(clippy::cast_possible_truncation)]
        let steps = (FADE_IN.as_millis() / FADE_STEP.as_millis()).max(1) as u32;
        let from = match player.lock().as_ref() {
            Some(p) => p.volume(),
            None => return,
        };
        for i in 1..=steps {
            if fade_gen.load(Ordering::Relaxed) != my_gen {
                return;
            }
            let target = {
                let st = state.lock();
                if st.muted { 0.0 } else { st.volume }
            };
            let v = lerp_volume(from, target, i, steps);
            if let Some(p) = player.lock().as_ref() {
                p.set_volume(v);
            }
            thread::sleep(FADE_STEP);
        }
    });
}

/// 暂停淡出线程：暂停时把音量从当前值线性降到 0（`FADE_OUT` 内完成），
/// 降完后才真正 `pause`。`fade_gen` 变化（用户恢复/切歌）即退出且不再 pause。
fn spawn_pause_fade_out(player: Arc<Mutex<Option<Player>>>, fade_gen: Arc<AtomicU64>, my_gen: u64) {
    thread::spawn(move || {
        // u128 → u32：分子分母均为编译期常量（600/30），不会截断
        #[allow(clippy::cast_possible_truncation)]
        let steps = (FADE_OUT.as_millis() / FADE_STEP.as_millis()).max(1) as u32;
        let from = match player.lock().as_ref() {
            Some(p) => p.volume(),
            None => return,
        };
        for i in 1..=steps {
            if fade_gen.load(Ordering::Relaxed) != my_gen {
                return;
            }
            let v = lerp_volume(from, 0.0, i, steps);
            if let Some(p) = player.lock().as_ref() {
                p.set_volume(v);
            }
            thread::sleep(FADE_STEP);
        }
        // 淡出完成且仍是当前代数：真正暂停
        if fade_gen.load(Ordering::Relaxed) == my_gen
            && let Some(p) = player.lock().as_ref()
        {
            p.pause();
        }
    });
}

/// seek 目标秒数 → 交织样本数（解码线程丢弃的样本量）。
///
/// Duration 非负、样本数取整：截断与无负号均为预期行为。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn seek_skip_samples(d: Duration, sample_rate: u32, channels: u16) -> usize {
    let n = d.as_secs_f64() * f64::from(sample_rate) * f64::from(channels);
    n.max(0.0) as usize
}

/// 音量渐变插值：`step`（1..=steps）从 `from` 线性走向 `to`。
///
/// 三处渐变（淡入/淡出/切歌淡出）共用；`to` 取 0 即淡出、取目标音量即淡入。
// steps 为编译期常量量级（≤ 20），u32 → f32 无精度损失
#[allow(clippy::cast_precision_loss)]
fn lerp_volume(from: f32, to: f32, step: u32, steps: u32) -> f32 {
    from + (to - from) * (step as f32 / steps as f32)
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

/// `player_set_playback_meta` 的参数（前端 MPRIS 元信息推送）。
#[derive(serde::Deserialize)]
pub struct PlaybackMetaArgs {
    pub id: Option<String>,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub art: Option<String>,
    pub length_secs: Option<f64>,
    pub repeat_all: bool,
    pub shuffle: bool,
}

/// 前端推送 MPRIS 展示元信息（切歌 / 循环 / 随机模式变化时调用）。
#[tauri::command]
pub fn player_set_playback_meta(engine: State<'_, PlayerEngine>, meta: PlaybackMetaArgs) {
    *engine.mpris_meta.lock() = MprisMeta {
        id: meta.id,
        title: meta.title,
        artist: meta.artist,
        album: meta.album,
        art_url: meta.art,
        length_secs: meta.length_secs,
        repeat_all: meta.repeat_all,
        shuffle: meta.shuffle,
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_state_defaults_to_full_volume() {
        // 回归保护：volume 默认必须 1.0（满音量）。
        // 曾因 derive(Default) 的 f32=0.0 导致首次播放音量条归零且无声。
        let st = EngineState::default();
        assert_eq!(st.volume, 1.0);
        assert!(!st.muted);
        assert!(!st.playing);
        assert!(st.current.is_none());
    }

    #[test]
    fn seek_skip_samples_math() {
        // 0.25s × 44100 × 2声道 = 22050 个交织样本
        assert_eq!(
            seek_skip_samples(Duration::from_secs_f64(0.25), 44100, 2),
            22_050
        );
        // 零秒不丢弃；亚样本截断
        assert_eq!(seek_skip_samples(Duration::ZERO, 44100, 2), 0);
        assert_eq!(seek_skip_samples(Duration::from_micros(1), 44100, 2), 0);
    }

    #[test]
    fn lerp_volume_endpoints() {
        // 淡出：首步递减、末步恰为 0
        assert!((lerp_volume(0.8, 0.0, 1, 4) - 0.6).abs() < f32::EPSILON);
        assert_eq!(lerp_volume(0.8, 0.0, 4, 4), 0.0);
        // 淡入：末步恰为目标
        assert_eq!(lerp_volume(0.2, 1.0, 4, 4), 1.0);
        assert!((lerp_volume(0.2, 1.0, 2, 4) - 0.6).abs() < f32::EPSILON);
    }
}
