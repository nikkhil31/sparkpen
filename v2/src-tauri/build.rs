use tauri_build::{AppManifest, Attributes};

// Every command registered in lib.rs `generate_handler!`. Listing them here makes each one need
// an explicit `allow-<command>` permission in a capability (capabilities alone do not scope
// app commands). Keep in sync with lib.rs.
const COMMANDS: &[&str] = &[
    "get_settings",
    "save_settings",
    "pause_hotkey",
    "resume_hotkey",
    "has_api_key",
    "set_api_key",
    "app_status",
    "open_accessibility_settings",
    "accessibility_status",
    "get_onboarding",
    "set_onboarding",
    "reset_onboarding",
    "preview_fix",
    "get_autostart",
    "set_autostart",
    "dismiss_notice",
    "verify_api_key",
    "window_chrome",
    "restart_app",
    "crash_report",
    "dismiss_crash_report",
    "diagnostics_preview",
    "report_frontend_error",
    "check_manual_update",
];

fn main() {
    tauri_build::try_build(Attributes::new().app_manifest(AppManifest::new().commands(COMMANDS)))
        .expect("failed to run tauri-build");
}
