// Nexzora Planner for Windows: a hardened Tauri v2 shell around
// https://plan.nexzora.lk. No secrets live in this binary (see config.rs).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod commands;
mod config;
mod deeplink;
mod focus;
mod pkce;
mod policy;
mod shell;

use std::sync::atomic::Ordering;

use tauri::{Manager, RunEvent, WindowEvent};

fn main() {
    // Set by the autostart entry: start quietly in the tray.
    let start_minimized = std::env::args().any(|arg| arg == "--minimized");

    let app = tauri::Builder::default()
        // Must be the first plugin: a second launch (for example from a
        // nexzora-planner:// link) hands its arguments to this instance.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            shell::show_main(app);
        }))
        .plugin(tauri_plugin_deep_link::init())
        .plugin(
            tauri_plugin_window_state::Builder::default()
                .with_state_flags(shell::window_state_flags())
                .with_denylist(&[shell::MINI_LABEL, shell::OFFLINE_LABEL])
                .build(),
        )
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--minimized"]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_opener::init())
        .manage(shell::AppState::new(start_minimized))
        .invoke_handler(tauri::generate_handler![
            commands::start_desktop_login,
            commands::consume_pending_auth,
            commands::sync_focus_state,
            commands::set_mini_focus_visible,
            commands::notify,
            commands::get_autostart,
            commands::set_autostart,
            commands::check_for_update,
            commands::install_update,
            commands::open_external,
            commands::mini_focus_action,
            commands::get_focus_state,
            commands::retry_connect,
        ])
        // Close (X) hides to the tray; only "Quit" ends the app.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event {
                if !window.state::<shell::AppState>().quitting.load(Ordering::SeqCst) {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .setup(|app| shell::setup(app))
        .build(tauri::generate_context!())
        .expect("failed to start Nexzora Planner");

    app.run(|handle, event| {
        if let RunEvent::ExitRequested { api, code, .. } = event {
            // Keep running in the tray unless "Quit" (or an update restart) asked to exit.
            if code.is_none() && !handle.state::<shell::AppState>().quitting.load(Ordering::SeqCst) {
                api.prevent_exit();
            }
        }
    });
}
