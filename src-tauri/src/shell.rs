//! Windows, tray, global shortcut, deep links, connectivity, updates.

use std::net::{TcpStream, ToSocketAddrs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::menu::{CheckMenuItem, CheckMenuItemBuilder, MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Wry};
use tauri_plugin_autostart::ManagerExt as AutostartExt;
use tauri_plugin_deep_link::DeepLinkExt;
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
use tauri_plugin_notification::NotificationExt;
use tauri_plugin_opener::OpenerExt;
use tauri_plugin_updater::UpdaterExt;
use tauri_plugin_window_state::{AppHandleExt, StateFlags};
use url::Url;

use crate::focus::{self, FocusSyncState};
use crate::pkce::AuthSlots;
use crate::policy::{self, Navigation};
use crate::{bridge, config, deeplink};

pub const MAIN_LABEL: &str = "main";
pub const MINI_LABEL: &str = "mini-focus";
pub const OFFLINE_LABEL: &str = "offline";
const TRAY_ID: &str = "nexzora-tray";

pub const EVENT_AUTH_READY: &str = "nexzora:auth-ready";
pub const EVENT_QUICK_ADD: &str = "nexzora:quick-add";
pub const EVENT_OPEN_FOCUS: &str = "nexzora:open-focus";
pub const EVENT_MINI_ACTION: &str = "nexzora:mini-focus-action";
pub const EVENT_FOCUS_STATE: &str = "nexzora:focus-state";

const MINI_WIDTH: f64 = 320.0;
const MINI_HEIGHT: f64 = 64.0;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(3);
const NOTIFY_LIMIT: usize = 10; // per minute

pub struct AppState {
    pub planner: Url,
    pub lms: Url,
    pub auth: Mutex<AuthSlots>,
    pub focus: Mutex<FocusSyncState>,
    pub quitting: AtomicBool,
    pub start_minimized: bool,
    connecting: AtomicBool,
    autostart_item: Mutex<Option<CheckMenuItem<Wry>>>,
    notifications: Mutex<Vec<Instant>>,
}

impl AppState {
    pub fn new(start_minimized: bool) -> Self {
        Self {
            planner: config::planner_url(),
            lms: config::lms_url(),
            auth: Mutex::new(AuthSlots::default()),
            focus: Mutex::new(FocusSyncState::default()),
            quitting: AtomicBool::new(false),
            start_minimized,
            connecting: AtomicBool::new(false),
            autostart_item: Mutex::new(None),
            notifications: Mutex::new(Vec::new()),
        }
    }

    /// At most NOTIFY_LIMIT native notifications a minute.
    pub fn allow_notification(&self) -> bool {
        let now = Instant::now();
        let mut sent = lock(&self.notifications);
        sent.retain(|at| now.saturating_duration_since(*at) < Duration::from_secs(60));
        if sent.len() >= NOTIFY_LIMIT {
            return false;
        }
        sent.push(now);
        true
    }
}

/// A poisoned lock (a panic elsewhere) must not take the app down.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub fn window_state_flags() -> StateFlags {
    StateFlags::all().difference(StateFlags::VISIBLE)
}

// --- Startup ---------------------------------------------------------------

pub fn setup(app: &mut App) -> Result<(), Box<dyn std::error::Error>> {
    let handle = app.handle().clone();

    #[cfg(debug_assertions)]
    {
        // http://localhost:3002 only exists in debug builds.
        let _ = handle.add_capability(include_str!("../capabilities-dev/dev.json"));
        #[cfg(windows)]
        let _ = handle.deep_link().register(config::DEEP_LINK_SCHEME);
    }

    build_tray(&handle)?;
    register_quick_add_shortcut(&handle);
    create_mini_focus(&handle)?;

    let links = handle.clone();
    handle.deep_link().on_open_url(move |event| {
        for url in event.urls() {
            handle_deep_link(&links, url.as_str());
        }
    });
    if let Ok(Some(urls)) = handle.deep_link().get_current() {
        for url in urls {
            handle_deep_link(&handle, url.as_str());
        }
    }

    let show = !handle.state::<AppState>().start_minimized;
    connect(handle, show);
    Ok(())
}

// --- Connectivity, main window, offline screen ------------------------------

/// DNS + TCP to the planner host (no data sent): enough to tell "offline"
/// from "online" without an HTTP client in the app.
pub fn reachable(url: &Url) -> bool {
    let (Some(host), Some(port)) = (url.host_str(), url.port_or_known_default()) else {
        return false;
    };
    let Ok(addresses) = (host, port).to_socket_addrs() else {
        return false;
    };
    addresses.take(4).any(|address| TcpStream::connect_timeout(&address, CONNECT_TIMEOUT).is_ok())
}

/// Opens the planner when it is reachable, else the offline screen.
pub fn connect(app: AppHandle, show: bool) {
    let planner = {
        let state = app.state::<AppState>();
        if state.connecting.swap(true, Ordering::SeqCst) {
            return;
        }
        state.planner.clone()
    };
    tauri::async_runtime::spawn(async move {
        let online = tauri::async_runtime::spawn_blocking(move || reachable(&planner)).await.unwrap_or(false);
        let _ = if online { open_main(&app, show) } else { open_offline(&app, show) };
        app.state::<AppState>().connecting.store(false, Ordering::SeqCst);
    });
}

/// "Retry Now" / the 5-second check on the offline screen.
pub async fn retry(app: AppHandle) -> bool {
    let planner = app.state::<AppState>().planner.clone();
    let online = tauri::async_runtime::spawn_blocking(move || reachable(&planner)).await.unwrap_or(false);
    if online {
        let _ = open_main(&app, true);
    }
    online
}

fn reveal(window: &WebviewWindow) {
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn open_main(app: &AppHandle, show: bool) -> tauri::Result<()> {
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        if show {
            reveal(&window);
        }
        return Ok(());
    }
    let (planner, lms) = {
        let state = app.state::<AppState>();
        (state.planner.clone(), state.lms.clone())
    };
    let script = bridge::script(&planner, &app.package_info().version.to_string(), cfg!(not(debug_assertions)));
    let opener = app.clone();
    let start = planner.clone();
    let window = WebviewWindowBuilder::new(app, MAIN_LABEL, WebviewUrl::External(start))
        .title("Nexzora Planner")
        .inner_size(1180.0, 780.0)
        .min_inner_size(420.0, 640.0)
        .center()
        .visible(false)
        .initialization_script(&script)
        .on_navigation(move |url| match policy::navigation_decision(url, &planner, &lms) {
            Navigation::Allow => true,
            Navigation::OpenExternal(target) => {
                let _ = opener.opener().open_url(target.as_str(), None::<&str>);
                false
            }
            Navigation::Block => false,
        })
        .build()?;
    if let Some(offline) = app.get_webview_window(OFFLINE_LABEL) {
        let _ = offline.destroy();
    }
    if show {
        reveal(&window);
    }
    Ok(())
}

pub fn open_offline(app: &AppHandle, show: bool) -> tauri::Result<()> {
    if app.get_webview_window(MAIN_LABEL).is_some() {
        return Ok(());
    }
    if let Some(window) = app.get_webview_window(OFFLINE_LABEL) {
        if show {
            reveal(&window);
        }
        return Ok(());
    }
    let window = WebviewWindowBuilder::new(app, OFFLINE_LABEL, WebviewUrl::App("offline.html".into()))
        .title("Nexzora Planner")
        .inner_size(480.0, 560.0)
        .resizable(false)
        .maximizable(false)
        .center()
        .visible(false)
        .build()?;
    if show {
        reveal(&window);
    }
    Ok(())
}

/// Tray, shortcut, deep link, second launch: bring the planner up (or the
/// offline screen, or try to connect again).
pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_LABEL) {
        reveal(&window);
    } else if let Some(window) = app.get_webview_window(OFFLINE_LABEL) {
        reveal(&window);
    } else {
        connect(app.clone(), true);
    }
}

fn toggle_main(app: &AppHandle) {
    match app.get_webview_window(MAIN_LABEL) {
        Some(window) if window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false) => {
            let _ = window.hide();
        }
        _ => show_main(app),
    }
}

pub fn quick_add(app: &AppHandle) {
    show_main(app);
    let _ = app.emit(EVENT_QUICK_ADD, ());
}

pub fn open_focus(app: &AppHandle) {
    show_main(app);
    let _ = app.emit(EVENT_OPEN_FOCUS, ());
}

// --- Mini focus bar ------------------------------------------------------------

fn create_mini_focus(app: &AppHandle) -> tauri::Result<()> {
    let mut builder = WebviewWindowBuilder::new(app, MINI_LABEL, WebviewUrl::App("mini-focus.html".into()))
        .title("Nexzora Focus")
        .inner_size(MINI_WIDTH, MINI_HEIGHT)
        .resizable(false)
        .maximizable(false)
        .minimizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .visible(false);
    if let Ok(Some(monitor)) = app.primary_monitor() {
        let scale = monitor.scale_factor();
        let size = monitor.size().to_logical::<f64>(scale);
        let origin = monitor.position().to_logical::<f64>(scale);
        builder = builder.position(origin.x + size.width - MINI_WIDTH - 24.0, origin.y + 24.0);
    }
    builder.build()?;
    Ok(())
}

pub fn set_mini_visible(app: &AppHandle, visible: bool) {
    if let Some(window) = app.get_webview_window(MINI_LABEL) {
        let _ = if visible { window.show() } else { window.hide() };
    }
}

fn toggle_mini(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MINI_LABEL) {
        let visible = window.is_visible().unwrap_or(false);
        set_mini_visible(app, !visible);
    }
}

pub fn sync_focus(app: &AppHandle, state: FocusSyncState) {
    let state = state.sanitized();
    *lock(&app.state::<AppState>().focus) = state.clone();
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(focus::tooltip(&state)));
    }
    let _ = app.emit(EVENT_FOCUS_STATE, state);
}

// --- Deep links ---------------------------------------------------------------------

pub fn handle_deep_link(app: &AppHandle, raw: &str) {
    let Some(callback) = deeplink::parse_auth_callback(raw) else {
        return;
    };
    let accepted = lock(&app.state::<AppState>().auth).accept_callback(&callback, Instant::now()).is_ok();
    drop(callback);
    if accepted {
        show_main(app);
        let _ = app.emit(EVENT_AUTH_READY, ());
    }
}

// --- Global shortcut ---------------------------------------------------------------

fn quick_add_shortcut() -> Shortcut {
    Shortcut::new(Some(Modifiers::CONTROL | Modifiers::SHIFT), Code::KeyN)
}

fn register_quick_add_shortcut(app: &AppHandle) {
    let wanted = quick_add_shortcut();
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, shortcut, event| {
            if shortcut == &wanted && event.state() == ShortcutState::Pressed {
                quick_add(app);
            }
        })
        .build();
    // Another program may already own Ctrl+Shift+N: the app still runs.
    if app.plugin(plugin).is_ok() {
        let _ = app.global_shortcut().register(quick_add_shortcut());
    }
}

// --- Autostart -----------------------------------------------------------------------

pub fn autostart_enabled(app: &AppHandle) -> bool {
    app.autolaunch().is_enabled().unwrap_or(false)
}

/// Returns the real state afterwards (also shown in the tray check item).
pub fn set_autostart(app: &AppHandle, enabled: bool) -> bool {
    let manager = app.autolaunch();
    let _ = if enabled { manager.enable() } else { manager.disable() };
    let actual = manager.is_enabled().unwrap_or(false);
    if let Some(item) = lock(&app.state::<AppState>().autostart_item).as_ref() {
        let _ = item.set_checked(actual);
    }
    actual
}

// --- Tray ------------------------------------------------------------------------------

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    // `*_item` names: a local `quit` / `focus` would shadow the quit()
    // function and the focus module inside this function.
    let open_item = MenuItemBuilder::new("Open Nexzora Planner").id("open").build(app)?;
    let quick_item = MenuItemBuilder::new("Quick Add Task (Ctrl+Shift+N)").id("quick-add").build(app)?;
    let focus_item = MenuItemBuilder::new("Open Focus Timer").id("focus").build(app)?;
    let mini_item = MenuItemBuilder::new("Toggle Mini Focus Bar").id("mini").build(app)?;
    let autostart_item = CheckMenuItemBuilder::new("Start with Windows")
        .id("autostart")
        .checked(autostart_enabled(app))
        .build(app)?;
    let update_item = MenuItemBuilder::new("Check for Updates").id("update").build(app)?;
    let quit_item = MenuItemBuilder::new("Quit Nexzora Planner").id("quit").build(app)?;
    let menu = MenuBuilder::new(app)
        .item(&open_item)
        .item(&quick_item)
        .item(&focus_item)
        .item(&mini_item)
        .separator()
        .item(&autostart_item)
        .item(&update_item)
        .separator()
        .item(&quit_item)
        .build()?;
    *lock(&app.state::<AppState>().autostart_item) = Some(autostart_item);

    let mut tray = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip("Nexzora Planner")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().0.as_str() {
            "open" => show_main(app),
            "quick-add" => quick_add(app),
            "focus" => open_focus(app),
            "mini" => toggle_mini(app),
            "autostart" => {
                let wanted = !autostart_enabled(app);
                set_autostart(app, wanted);
            }
            "update" => tray_update(app.clone()),
            "quit" => quit(app),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                toggle_main(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

pub fn quit(app: &AppHandle) {
    app.state::<AppState>().quitting.store(true, Ordering::SeqCst);
    let _ = app.save_window_state(window_state_flags());
    app.exit(0);
}

// --- Notifications ------------------------------------------------------------------------

pub fn native_notify(app: &AppHandle, title: &str, body: &str) -> Result<(), String> {
    app.notification()
        .builder()
        .title(title)
        .body(body)
        .show()
        .map_err(|_| "Windows did not accept the notification".to_string())
}

// --- Updates (Ed25519-signed, tauri-plugin-updater) -------------------------------------------

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

/// The updater's public key is set (not the placeholder) in tauri.conf.json.
pub fn pubkey_configured(config_json: &str) -> bool {
    serde_json::from_str::<serde_json::Value>(config_json)
        .ok()
        .and_then(|config| config.pointer("/plugins/updater/pubkey").and_then(|v| v.as_str()).map(str::to_owned))
        .is_some_and(|key| !key.trim().is_empty() && !key.contains("REPLACE_WITH"))
}

fn updates_configured() -> bool {
    pubkey_configured(include_str!("../tauri.conf.json"))
}

const UPDATES_OFF: &str = "Updates are not set up in this build yet.";

pub async fn check_update(app: &AppHandle) -> Result<UpdateInfo, String> {
    if !updates_configured() {
        return Err(UPDATES_OFF.into());
    }
    let updater = app.updater().map_err(|_| "The updater is not available".to_string())?;
    match updater.check().await.map_err(|_| "Could not check for updates".to_string())? {
        Some(update) => Ok(UpdateInfo {
            available: true,
            version: Some(update.version.clone()),
            notes: update.body.clone().map(|notes| focus::clean_text(&notes, 500)),
        }),
        None => Ok(UpdateInfo { available: false, version: None, notes: None }),
    }
}

/// Downloads, verifies the Ed25519 signature (the plugin refuses anything
/// not signed by our key), installs, and restarts.
pub async fn install_update(app: &AppHandle) -> Result<(), String> {
    if !updates_configured() {
        return Err(UPDATES_OFF.into());
    }
    let updater = app.updater().map_err(|_| "The updater is not available".to_string())?;
    let Some(update) = updater.check().await.map_err(|_| "Could not check for updates".to_string())? else {
        return Ok(());
    };
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|_| "The update could not be installed".to_string())?;
    let _ = app.save_window_state(window_state_flags());
    app.restart();
}

fn tray_update(app: AppHandle) {
    tauri::async_runtime::spawn(async move {
        match check_update(&app).await {
            Ok(info) if info.available => {
                let version = info.version.unwrap_or_default();
                let _ = native_notify(&app, "Updating Nexzora Planner", &format!("Installing version {version}…"));
                if let Err(message) = install_update(&app).await {
                    let _ = native_notify(&app, "Update failed", &message);
                }
            }
            Ok(_) => {
                let _ = native_notify(&app, "Nexzora Planner", "You have the latest version.");
            }
            Err(message) => {
                let _ = native_notify(&app, "Nexzora Planner", &message);
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn placeholder_pubkey_means_updates_off() {
        assert!(!pubkey_configured(r#"{"plugins":{"updater":{"pubkey":"REPLACE_WITH_YOUR_TAURI_UPDATER_PUBLIC_KEY"}}}"#));
        assert!(!pubkey_configured(r#"{"plugins":{"updater":{"pubkey":""}}}"#));
        assert!(!pubkey_configured(r#"{"plugins":{}}"#));
        assert!(pubkey_configured(r#"{"plugins":{"updater":{"pubkey":"dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk="}}}"#));
    }

    #[test]
    fn notification_rate_limit() {
        let state = AppState::new(false);
        for _ in 0..NOTIFY_LIMIT {
            assert!(state.allow_notification());
        }
        assert!(!state.allow_notification());
    }
}
