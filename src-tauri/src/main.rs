#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
// tauri command 的参数形态（State/String 按值收取）会触发 pedantic::needless_pass_by_value，属误报
#![allow(clippy::needless_pass_by_value)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Manager, WindowEvent};

mod ampache;
mod player;
mod secrets;

fn main() {
    let engine = player::PlayerEngine::default();
    // 关窗淡出标志：首次 CloseRequested 置位并拦下，淡出完成后 window.close()
    // 二次触发时见标志放行，避免无限拦截
    let closing = Arc::new(AtomicBool::new(false));
    let engine_h = engine.clone();

    tauri::Builder::default()
        .plugin(tauri_plugin_fs::init())
        .manage(engine)
        .manage(ampache::AmpacheClient::default())
        .invoke_handler(tauri::generate_handler![
            player::player_load,
            player::player_play,
            player::player_pause,
            player::player_toggle,
            player::player_seek,
            player::player_set_volume,
            player::player_mute,
            player::player_state,
            player::player_set_playback_meta,
            ampache::ampache_handshake,
            ampache::ampache_ping,
            ampache::ampache_songs,
            ampache::ampache_goodbye,
            ampache::ampache_session,
            secrets::secret_set,
            secrets::secret_get,
            secrets::secret_delete,
            secrets::secrets_keyring_available,
        ])
        .setup(|app| {
            // Linux：向桌面环境声明 MPRIS 播放器（媒体键路由）
            #[cfg(target_os = "linux")]
            {
                let engine = app.state::<player::PlayerEngine>().inner().clone();
                let handle = app.handle().clone();
                tauri::async_runtime::spawn(player::mpris::serve(handle, engine));
            }
            // Windows：向系统注册 SMTC 播放器（媒体键 / 通知中心控制）
            #[cfg(target_os = "windows")]
            {
                let engine = app.state::<player::PlayerEngine>().inner().clone();
                let handle = app.handle().clone();
                player::smtc::start(handle, engine);
            }
            Ok(())
        })
        .on_window_event(move |window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if closing.load(Ordering::SeqCst) {
                    return; // 淡出已完成的二次关闭：放行，真正关闭窗口
                }
                api.prevent_close();
                closing.store(true, Ordering::SeqCst);
                let eng = engine_h.clone();
                let w = window.clone();
                // 后台线程淡出（阻塞 FADE_OUT），完成后真正关闭窗口
                std::thread::spawn(move || {
                    eng.fade_out_close();
                    let _ = w.close();
                });
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
