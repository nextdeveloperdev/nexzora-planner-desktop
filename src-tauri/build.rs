// Every app command is listed here, so each one needs an explicit
// `allow-<command>` permission in a capability (zero trust: the remote
// planner page, the mini focus bar, and the offline screen each get only
// their own commands).
pub const COMMANDS: &[&str] = &[
    // Main window (https://plan.nexzora.lk), see capabilities/default.json.
    "start_desktop_login",
    "consume_pending_auth",
    "sync_focus_state",
    "set_mini_focus_visible",
    "notify",
    "get_autostart",
    "set_autostart",
    "check_for_update",
    "install_update",
    "open_external",
    // Mini focus bar (local), capabilities/mini-focus.json.
    "mini_focus_action",
    "get_focus_state",
    // Offline screen (local), capabilities/offline.json.
    "retry_connect",
];

fn main() {
    println!("cargo:rerun-if-env-changed=NEXZORA_LMS_URL");
    println!("cargo:rerun-if-env-changed=NEXZORA_DEV_PLANNER_URL");
    tauri_build::try_build(
        tauri_build::Attributes::new()
            .app_manifest(tauri_build::AppManifest::new().commands(COMMANDS)),
    )
    .expect("failed to run tauri-build");
}
