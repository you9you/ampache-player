#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
// tauri command 的参数形态（State/String 按值收取）会触发 pedantic::needless_pass_by_value，属误报
#![allow(clippy::needless_pass_by_value)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tauri::WindowEvent;

mod ampache;
mod player;

#[tauri::command]
fn r_println(message: String) {
    println!("r_println: {message}");
}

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
            r_println,
            player::player_load,
            player::player_play,
            player::player_pause,
            player::player_toggle,
            player::player_seek,
            player::player_set_volume,
            player::player_mute,
            player::player_state,
            ampache::ampache_handshake,
            ampache::ampache_ping,
            ampache::ampache_songs,
            ampache::ampache_goodbye,
            ampache::ampache_session,
        ])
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
