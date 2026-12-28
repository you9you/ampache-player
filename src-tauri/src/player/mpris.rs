//! Linux MPRIS 服务端：向桌面环境（GNOME/KDE）声明「这是个播放器」，
//! 媒体键（播放/暂停、上一首、下一首、音量、seek）经 D-Bus 路由到这里。
//!
//! 传输动作（next/previous/seek 等需队列逻辑）经 `mpris://*` 事件交给前端
//! state 层执行（播放顺序/随机/循环状态在前端）；属性 getter 直接读引擎
//! 快照，永远新鲜、无需轮询推送。曲目展示元信息由前端经
//! `player_set_playback_meta` 推送到 `PlayerEngine::mpris_meta`。

use std::time::Duration;

use mpris_server::zbus::fdo;
use mpris_server::{
    LoopStatus, Metadata, PlaybackStatus, PlayerInterface, RootInterface, Server, Time, TrackId,
};
use tauri::{AppHandle, Emitter, Manager};

use super::{MprisMeta, PlayerEngine};

/// MPRIS 曲目标识路径前缀：`/org/mpris/MediaPlayer2/TrackList/ampache/<id>`。
const TRACK_ID_PREFIX: &str = "/org/mpris/MediaPlayer2/TrackList/ampache/";

pub struct AmpacheMpris {
    engine: PlayerEngine,
    app: AppHandle,
}

impl AmpacheMpris {
    fn emit(&self, event: &str, payload: impl serde::Serialize + Clone) {
        let _ = self.app.emit(event, payload);
    }

    fn meta(&self) -> MprisMeta {
        self.engine.mpris_meta.lock().clone()
    }

    fn has_current(&self) -> bool {
        self.engine.snapshot().id.is_some()
    }
}

// trait 方法签名固定为 async，实现侧不 await（仅发事件/读快照）属正常
#[allow(clippy::unused_async_trait_impl)]
impl RootInterface for AmpacheMpris {
    async fn raise(&self) -> fdo::Result<()> {
        if let Some(window) = self.app.webview_windows().values().next() {
            let _ = window.show();
            let _ = window.unminimize();
            let _ = window.set_focus();
        }
        Ok(())
    }

    async fn quit(&self) -> fdo::Result<()> {
        Ok(())
    }

    async fn can_quit(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn set_fullscreen(&self, _fullscreen: bool) -> mpris_server::zbus::Result<()> {
        Ok(())
    }

    async fn can_set_fullscreen(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn can_raise(&self) -> fdo::Result<bool> {
        Ok(true)
    }

    async fn has_track_list(&self) -> fdo::Result<bool> {
        Ok(false)
    }

    async fn identity(&self) -> fdo::Result<String> {
        Ok("Ampache Player".into())
    }

    async fn desktop_entry(&self) -> fdo::Result<String> {
        Ok("ampache-player".into())
    }

    async fn supported_uri_schemes(&self) -> fdo::Result<Vec<String>> {
        Ok(Vec::new())
    }

    async fn supported_mime_types(&self) -> fdo::Result<Vec<String>> {
        Ok(Vec::new())
    }
}

#[allow(clippy::unused_async_trait_impl)]
impl PlayerInterface for AmpacheMpris {
    async fn next(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "next");
        Ok(())
    }

    async fn previous(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "previous");
        Ok(())
    }

    async fn pause(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "pause");
        Ok(())
    }

    async fn play_pause(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "playpause");
        Ok(())
    }

    async fn stop(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "stop");
        Ok(())
    }

    async fn play(&self) -> fdo::Result<()> {
        self.emit("mpris://action", "play");
        Ok(())
    }

    async fn seek(&self, offset: Time) -> fdo::Result<()> {
        // i64 → f64：µs 值 ≤ ~10^8，远小于 2^53，精确无损
        #[allow(clippy::cast_precision_loss)]
        let target =
            (self.engine.snapshot().position + offset.as_micros() as f64 / 1_000_000.0).max(0.0);
        self.emit("mpris://seek", target);
        Ok(())
    }

    async fn set_position(&self, _track_id: TrackId, position: Time) -> fdo::Result<()> {
        if position.is_negative() {
            return Ok(());
        }
        // i64 → f64：秒值 ≤ 数千，精确无损
        #[allow(clippy::cast_precision_loss)]
        self.emit("mpris://seek", position.as_secs() as f64);
        Ok(())
    }

    async fn open_uri(&self, _uri: String) -> fdo::Result<()> {
        // 仅支持 Ampache 曲库内的曲目，不接受外部 URI。
        Ok(())
    }

    async fn playback_status(&self) -> fdo::Result<PlaybackStatus> {
        let snap = self.engine.snapshot();
        Ok(if snap.playing {
            PlaybackStatus::Playing
        } else if snap.id.is_some() {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Stopped
        })
    }

    async fn loop_status(&self) -> fdo::Result<LoopStatus> {
        Ok(if self.meta().repeat_all {
            LoopStatus::Playlist
        } else {
            LoopStatus::None
        })
    }

    async fn set_loop_status(&self, loop_status: LoopStatus) -> mpris_server::zbus::Result<()> {
        self.emit("mpris://set_loop", loop_status.as_str());
        Ok(())
    }

    async fn rate(&self) -> fdo::Result<f64> {
        Ok(1.0)
    }

    async fn set_rate(&self, _rate: f64) -> mpris_server::zbus::Result<()> {
        // 不支持变速播放，忽略。
        Ok(())
    }

    async fn shuffle(&self) -> fdo::Result<bool> {
        Ok(self.meta().shuffle)
    }

    async fn set_shuffle(&self, shuffle: bool) -> mpris_server::zbus::Result<()> {
        self.emit("mpris://set_shuffle", shuffle);
        Ok(())
    }

    async fn metadata(&self) -> fdo::Result<Metadata> {
        let meta = self.meta();
        let Some(id) = meta.id else {
            return Ok(Metadata::new());
        };
        let mut m = Metadata::new();
        m.set_trackid(Some(
            TrackId::try_from(format!("{TRACK_ID_PREFIX}{id}")).unwrap_or(TrackId::NO_TRACK),
        ));
        m.set_title(meta.title);
        m.set_artist(meta.artist.map(|a| [a]));
        m.set_album(meta.album);
        m.set_art_url(meta.art_url);
        if let Some(secs) = meta.length_secs {
            // f64 → i64：秒数量级（≤ 数千），截断即向下取整
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let micros = (secs * 1_000_000.0) as i64;
            m.set_length(Some(Time::from_micros(micros)));
        }
        Ok(m)
    }

    async fn volume(&self) -> fdo::Result<f64> {
        Ok(f64::from(self.engine.snapshot().volume))
    }

    async fn set_volume(&self, volume: f64) -> mpris_server::zbus::Result<()> {
        let clamped = volume.clamp(0.0, 1.0);
        // f64 → f32：音量范围 0..1，精度损失无意义
        #[allow(clippy::cast_possible_truncation)]
        self.engine.set_volume(clamped as f32);
        // 同步前端滑杆（暂停时监控线程不发状态事件）
        self.emit("mpris://volume", clamped);
        Ok(())
    }

    async fn position(&self) -> fdo::Result<Time> {
        // f64 → i64：秒数量级（≤ 数千），截断即向下取整
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let micros = (self.engine.snapshot().position * 1_000_000.0) as i64;
        Ok(Time::from_micros(micros))
    }

    async fn minimum_rate(&self) -> fdo::Result<f64> {
        Ok(1.0)
    }

    async fn maximum_rate(&self) -> fdo::Result<f64> {
        Ok(1.0)
    }

    async fn can_go_next(&self) -> fdo::Result<bool> {
        Ok(self.has_current())
    }

    async fn can_go_previous(&self) -> fdo::Result<bool> {
        Ok(self.has_current())
    }

    async fn can_play(&self) -> fdo::Result<bool> {
        Ok(self.has_current())
    }

    async fn can_pause(&self) -> fdo::Result<bool> {
        Ok(self.has_current())
    }

    async fn can_seek(&self) -> fdo::Result<bool> {
        Ok(self.has_current())
    }

    async fn can_control(&self) -> fdo::Result<bool> {
        Ok(true)
    }
}

/// 挂载 MPRIS 服务：占用 `org.mpris.MediaPlayer2.ampache-player.instance<pid>`。
/// D-Bus well-known name 每段须以字母开头，故 pid 段加 `instance` 前缀。
/// 会话总线未就绪时每 3 秒重试；服务建立后永久持有（任务不返回）。
pub async fn serve(app: AppHandle, engine: PlayerEngine) {
    let suffix = format!("ampache-player.instance{}", std::process::id());
    loop {
        match Server::new(
            &suffix,
            AmpacheMpris {
                engine: engine.clone(),
                app: app.clone(),
            },
        )
        .await
        {
            Ok(_server) => {
                eprintln!("MPRIS: 已注册 org.mpris.MediaPlayer2.{suffix}");
                std::future::pending::<()>().await;
            }
            Err(e) => {
                eprintln!("MPRIS: 注册失败（{e}），3 秒后重试");
                tokio::time::sleep(Duration::from_secs(3)).await;
            }
        }
    }
}
