//! The four commands the settings window calls.
//!
//! Deliberately small surface. Notably `get_api_key` does NOT exist: the UI is told only
//! *whether* a key is stored, never its value, so a stored secret never re-enters the DOM.

use std::time::Duration;

use tauri::{AppHandle, Manager, State};

use crate::hotkey::HotkeyState;
use crate::provider::{self, ProviderKind, Request};
use crate::secrets;
use crate::settings::Settings;

#[tauri::command]
pub fn get_settings() -> Settings {
    Settings::load().sanitized()
}

/// Save, then re-register the hotkey, then return what was ACTUALLY stored.
///
/// Returning the sanitized value matters: the UI would otherwise keep showing a timeout of
/// 0 that the clamp silently turned into 5, and the user would believe the wrong number.
#[tauri::command]
pub fn save_settings(app: AppHandle, hotkeys: State<'_, HotkeyState>, settings: Settings) -> Result<Settings, String> {
    let clean = settings.sanitized();

    // Re-register BEFORE saving. If the combo is unusable or already taken by another
    // application, the old one keeps working and nothing is written — better than saving a
    // hotkey that leaves the app with no way to be triggered.
    hotkeys.rebind(&app, &clean.hotkey)?;

    // Keeps `onboarded` from a stale window overwriting a first fix, under one lock.
    clean.save_from_ui()
}

/// The settings recorder starts listening: free the hotkey so the combo can be recorded.
#[tauri::command]
pub fn pause_hotkey(app: AppHandle, hotkeys: State<'_, HotkeyState>) {
    hotkeys.pause(&app);
}

/// The recorder stopped (saved, cancelled, blurred or unmounted): bind the hotkey again.
#[tauri::command]
pub fn resume_hotkey(app: AppHandle, hotkeys: State<'_, HotkeyState>) {
    hotkeys.resume(&app);
}

#[tauri::command]
pub fn has_api_key(provider: ProviderKind) -> bool {
    secrets::has(provider)
}

#[tauri::command]
pub fn set_api_key(provider: ProviderKind, key: String) -> Result<(), String> {
    secrets::set(provider, &key)
}

#[tauri::command]
pub fn get_autostart(app: AppHandle) -> bool {
    use tauri_plugin_autostart::ManagerExt;
    app.autolaunch().is_enabled().unwrap_or(false)
}

#[tauri::command]
pub fn set_autostart(app: AppHandle, enabled: bool) -> Result<(), String> {
    use tauri_plugin_autostart::ManagerExt;
    let al = app.autolaunch();
    if enabled {
        al.enable().map_err(|e| format!("could not enable start-at-login: {e}"))
    } else {
        al.disable().map_err(|e| format!("could not disable start-at-login: {e}"))
    }
}

/// Start-at-login was registered as `fixgrammar` before the rename. Move it over so the user
/// does not end up with two entries (or lose the one they had). The plugin names the entry
/// after the app, so the old one is a LaunchAgent plist (macOS) or an autostart `.desktop`
/// file (Linux). Skipped in dev builds: enabling would point login at the debug binary.
pub fn migrate_legacy_autostart(app: &AppHandle) {
    // The old fixgrammar app never shipped on Windows, so there is no entry to carry over.
    if cfg!(debug_assertions) || cfg!(target_os = "windows") {
        return;
    }
    use tauri_plugin_autostart::ManagerExt;
    let home = std::env::var("HOME").unwrap_or_default();
    let old = if cfg!(target_os = "macos") {
        std::path::PathBuf::from(&home).join("Library/LaunchAgents/fixgrammar.plist")
    } else {
        // The autostart plugin always writes under $HOME/.config, whatever XDG_CONFIG_HOME says.
        std::path::PathBuf::from(&home).join(".config/autostart/fixgrammar.desktop")
    };
    if old.exists() && std::fs::remove_file(&old).is_ok() {
        let _ = app.autolaunch().enable();
        flog!("moved the start-at-login entry from fixgrammar to Sparkpen");
    }
}

/// Show the settings window, creating it if the tray was clicked before it ever opened.
pub fn show_settings(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

// ---------------------------------------------------------------- keys + window

#[derive(serde::Serialize)]
pub struct VerifyResult {
    pub elapsed_ms: u64,
    pub sample: String,
}

#[derive(serde::Serialize)]
pub struct VerifyError {
    pub message: String,
    /// True for a 401/403: the key is wrong, so "Save anyway" would be a mistake.
    pub rejected: bool,
}

/// Try a key on a fixed sample WITHOUT storing it. The UI calls `set_api_key` only on success
/// (or "Save anyway" after a network error).
#[tauri::command]
pub async fn verify_api_key(provider: ProviderKind, key: String, model: String) -> Result<VerifyResult, VerifyError> {
    let defaults = Settings::default();
    let model =
        if model.trim().is_empty() { defaults.model_for(provider).to_string() } else { model.trim().to_string() };
    let started = std::time::Instant::now();
    let res = tauri::async_runtime::spawn_blocking(move || {
        let req = Request {
            text: "this sentence have a mistake",
            model: &model,
            timeout: Duration::from_secs(30),
            api_key: Some(&key),
            style: "",
        };
        provider::correct(provider, &req)
    })
    .await
    .map_err(|e| VerifyError { message: e.to_string(), rejected: false })?;
    match res {
        Ok(sample) => Ok(VerifyResult { elapsed_ms: started.elapsed().as_millis() as u64, sample }),
        Err(e) => Err(VerifyError {
            rejected: matches!(e, provider::ProviderError::NotConfigured(_)),
            message: e.to_string(),
        }),
    }
}

#[derive(serde::Serialize)]
pub struct Chrome {
    pub platform: &'static str,
    pub overlay_titlebar: bool,
    pub vibrancy: bool,
}

/// What the window actually looks like, so the webview can match it. Rust knows the truth.
#[tauri::command]
pub fn window_chrome() -> Chrome {
    let mac = cfg!(target_os = "macos");
    Chrome {
        platform: if mac {
            "macos"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "linux"
        },
        overlay_titlebar: mac,
        vibrancy: mac,
    }
}

#[tauri::command]
pub fn restart_app(app: AppHandle) {
    crate::crash::clean_exit();
    app.restart();
}
