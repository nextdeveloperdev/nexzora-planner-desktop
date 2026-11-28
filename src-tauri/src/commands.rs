//! IPC commands. Capabilities already limit who may call what (build.rs +
//! capabilities/*.json); each command checks again (defence in depth):
//! planner commands only from the "main" webview while it shows the planner
//! origin, mini focus commands only from "mini-focus", retry only from
//! "offline".

use std::time::Instant;

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, State, Webview};
use tauri_plugin_opener::OpenerExt;
use zeroize::{Zeroize, ZeroizeOnDrop};

use crate::focus::{self, FocusSyncState};
use crate::pkce;
use crate::policy;
use crate::shell::{self, AppState, MAIN_LABEL, MINI_LABEL, OFFLINE_LABEL};

const DENIED: &str = "Not allowed";

fn ensure_planner(webview: &Webview, state: &AppState) -> Result<(), String> {
    if webview.label() != MAIN_LABEL {
        return Err(DENIED.into());
    }
    let url = webview.url().map_err(|_| DENIED.to_string())?;
    if url.origin() != state.planner.origin() {
        return Err(DENIED.into());
    }
    Ok(())
}

fn ensure_label(webview: &Webview, label: &str) -> Result<(), String> {
    if webview.label() == label {
        Ok(())
    } else {
        Err(DENIED.into())
    }
}

// --- Main window (the planner) ----------------------------------------------

/// Makes (or reuses) the PKCE verifier + state in memory and opens
/// `${LMS}/login?desktop=1&challenge=…&state=…` in the default browser.
#[tauri::command]
pub fn start_desktop_login(app: AppHandle, webview: Webview, state: State<'_, AppState>) -> Result<(), String> {
    ensure_planner(&webview, &state)?;
    let (challenge, mut login_state) = shell::lock(&state.auth).begin(Instant::now());
    let url = pkce::login_url(&state.lms, &challenge, &login_state);
    login_state.zeroize();
    app.opener()
        .open_url(url.as_str(), None::<&str>)
        .map_err(|_| "Could not open your browser".to_string())
}

#[derive(Serialize, Zeroize, ZeroizeOnDrop)]
#[serde(rename_all = "camelCase")]
pub struct AuthPayload {
    code: String,
    code_verifier: String,
    state: String,
}

/// `{ code, codeVerifier, state }` once, then null.
#[tauri::command]
pub fn consume_pending_auth(webview: Webview, state: State<'_, AppState>) -> Result<Option<AuthPayload>, String> {
    ensure_planner(&webview, &state)?;
    let taken = shell::lock(&state.auth).consume(Instant::now());
    Ok(taken.map(|exchange| AuthPayload {
        code: exchange.code.clone(),
        code_verifier: exchange.code_verifier.clone(),
        state: exchange.state.clone(),
    }))
}

#[tauri::command]
pub fn sync_focus_state(app: AppHandle, webview: Webview, state: State<'_, AppState>, focus: FocusSyncState) -> Result<(), String> {
    ensure_planner(&webview, &state)?;
    shell::sync_focus(&app, focus);
    Ok(())
}

#[tauri::command]
pub fn set_mini_focus_visible(app: AppHandle, webview: Webview, state: State<'_, AppState>, visible: bool) -> Result<(), String> {
    ensure_planner(&webview, &state)?;
    shell::set_mini_visible(&app, visible);
    Ok(())
}

#[tauri::command]
pub fn notify(app: AppHandle, webview: Webview, state: State<'_, AppState>, title: String, body: String) -> Result<(), String> {
    ensure_planner(&webview, &state)?;
    let title = focus::clean_text(&title, 80);
    let body = focus::clean_text(&body, 240);
    if title.is_empty() {
        return Err("A notification needs a title".into());
    }
    if !state.allow_notification() {
        return Err("Too many notifications".into());
    }
    shell::native_notify(&app, &title, &body)
}

#[tauri::command]
pub fn get_autostart(app: AppHandle, webview: Webview, state: State<'_, AppState>) -> Result<bool, String> {
    ensure_planner(&webview, &state)?;
    Ok(shell::autostart_enabled(&app))
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, webview: Webview, state: State<'_, AppState>, enabled: bool) -> Result<bool, String> {
    ensure_planner(&webview, &state)?;
    Ok(shell::set_autostart(&app, enabled))
}

#[tauri::command]
pub async fn check_for_update(app: AppHandle, webview: Webview) -> Result<shell::UpdateInfo, String> {
    {
        let state = app.state::<AppState>();
        ensure_planner(&webview, &state)?;
    }
    shell::check_update(&app).await
}

#[tauri::command]
pub async fn install_update(app: AppHandle, webview: Webview) -> Result<(), String> {
    {
        let state = app.state::<AppState>();
        ensure_planner(&webview, &state)?;
    }
    shell::install_update(&app).await
}

/// https links only (validated again here, whatever the page sent).
#[tauri::command]
pub fn open_external(app: AppHandle, webview: Webview, state: State<'_, AppState>, url: String) -> Result<(), String> {
    ensure_planner(&webview, &state)?;
    let target = policy::external_url(&url).ok_or_else(|| "Only https links can be opened".to_string())?;
    app.opener()
        .open_url(target.as_str(), None::<&str>)
        .map_err(|_| "Could not open your browser".to_string())
}

// --- Mini focus bar (local window) ----------------------------------------------

#[tauri::command]
pub fn mini_focus_action(app: AppHandle, webview: Webview, action: String) -> Result<(), String> {
    ensure_label(&webview, MINI_LABEL)?;
    let action = match action.as_str() {
        "toggle" => "toggle",
        "stop" => "stop",
        "open-main" => "open-main",
        _ => return Err(DENIED.into()),
    };
    if action == "open-main" {
        shell::show_main(&app);
    }
    app.emit(shell::EVENT_MINI_ACTION, action).map_err(|_| "Could not reach the planner".to_string())
}

#[tauri::command]
pub fn get_focus_state(webview: Webview, state: State<'_, AppState>) -> Result<FocusSyncState, String> {
    ensure_label(&webview, MINI_LABEL)?;
    Ok(shell::lock(&state.focus).clone())
}

// --- Offline screen (local window) --------------------------------------------------

#[tauri::command]
pub async fn retry_connect(app: AppHandle, webview: Webview) -> Result<bool, String> {
    ensure_label(&webview, OFFLINE_LABEL)?;
    Ok(shell::retry(app).await)
}
