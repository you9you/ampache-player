#![cfg_attr(
    all(not(debug_assertions), target_os = "windows"),
    windows_subsystem = "windows"
)]
// tauri command 的参数形态（State/String 按值收取）会触发 pedantic::needless_pass_by_value，属误报
#![allow(clippy::needless_pass_by_value)]

mod ampache;
mod player;

#[tauri::command]
fn r_println(message: String) {
    println!("r_println: {message}");
}

fn main() {
    tauri::Builder::default()
        .plugin(tauri_plugin_http::init())
        .plugin(tauri_plugin_fs::init())
        .manage(player::PlayerEngine::default())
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
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
