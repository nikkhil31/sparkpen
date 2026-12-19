//! Sparkpen v2 — select text anywhere, press the hotkey, get it corrected in place.
//!
//! Phases 0–3 of docs/superpowers/specs/2026-08-06-v2-tauri-desktop-app-plan.md.
//! Packaging is phase 4.
//!
//! Module map:
//!   text      pure helpers (whitespace, output validation) — where v1's two worst bugs live
//!   provider  Anthropic / OpenAI / Gemini / OpenRouter with your own key
//!   secrets   API keys in the OS keychain, never in the settings file
//!   input     synthetic copy/paste + focus, per platform; carries the modifier lesson
//!   flow      capture → correct → guarded paste, with the concurrency model
//!   pill      the status overlay: a second non-focusable window
//!   hotkey    parsing + live rebinding
//!   settings  what the user can change; deliberately holds no secrets
//!   commands  the four calls the settings window makes

#[macro_use]
mod log;
mod commands;
mod crash;
mod diagnostics;
mod env;
mod flow;
mod hotkey;
mod http;
mod input;
mod manual_update;
mod pill;
mod provider;
mod secrets;
mod settings;
mod status;
mod text;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::TrayIconBuilder;
use tauri::{AppHandle, Manager, WindowEvent};
use tauri_plugin_global_shortcut::ShortcutState;

use flow::{Outcome, Runner};
use hotkey::HotkeyState;
use settings::Settings;

fn report(outcome: &Outcome) {
    let (status, head, hint) = outcome.display();
    let marker = match status {
        "ok" => "✓",
        "warn" => "!",
        _ => "×",
    };
    flog!("{marker} {head} — {hint}");
}

fn fire(app: AppHandle) {
    use tauri::Emitter;

    // The settings webview must never take part in a real fix: a synthetic copy would read
    // from our own window and the paste would land in it. Route the press to the playground,
    // which uses the safe path (no clipboard, no focus change).
    if let Some(w) = app.get_webview_window("main") {
        if w.is_visible().unwrap_or(false) && w.is_focused().unwrap_or(false) {
            let _ = w.emit("hotkey-in-settings", ());
            return;
        }
    }

    let runner = app.state::<Runner>().inner().clone();
    let settings = Settings::load().sanitized();
    let kind = settings.provider;
    diagnostics::set_provider(kind);
    diagnostics::crumb("hotkey_pressed");
    let started = std::time::Instant::now();
    let outcome = runner.run(&app, &settings, &|| secrets::get(kind));
    diagnostics::crumb("fix_finished");
    report(&outcome);

    if matches!(outcome, Outcome::Fixed { .. }) {
        Settings::mark_onboarded();
    }
    // Metadata only, never the text.
    let last = status::LastFix::from_outcome(&outcome, started.elapsed());
    *app.state::<status::LastFixState>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(last.clone());
    let _ = app.emit_to("main", "fix-finished", last);
}

fn build_tray(app: &AppHandle) -> tauri::Result<()> {
    let settings_item = MenuItem::with_id(app, "settings", "Settings…", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&settings_item, &quit_item])?;

    // macOS menu bars want a one-colour template image that the system tints for light and
    // dark. Elsewhere the full-colour app icon is the safer choice (a black glyph vanishes on
    // a dark panel).
    #[cfg(target_os = "macos")]
    let icon = tauri::image::Image::from_bytes(include_bytes!("../icons/tray-template@2x.png"))?;
    #[cfg(not(target_os = "macos"))]
    let icon =
        app.default_window_icon().cloned().ok_or_else(|| tauri::Error::AssetNotFound("default window icon".into()))?;

    let builder = TrayIconBuilder::with_id("main");
    // macOS draws a template icon in the menu bar's own colour; elsewhere the full-colour icon is used.
    #[cfg(target_os = "macos")]
    let builder = builder.icon_templated(icon);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.icon(icon);
    builder
        .tooltip("Sparkpen — click for settings")
        // Left-click opens the menu. Without this, a left click does nothing on GNOME and
        // the app looks broken to anyone who does not think to right-click a tray icon.
        .show_menu_on_left_click(true)
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "settings" => commands::show_settings(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // First, so a panic anywhere later (including in plugin setup) is recorded.
    crash::install();
    diagnostics::init();
    tauri::Builder::default()
        // MUST be registered first, before anything with global side effects.
        //
        // Launching from the app grid while a copy is already running produced a second
        // instance that could not grab the hotkey (X11 grabs are exclusive) and had no window
        // to show — so it just sat there, invisible and useless, while the user concluded the
        // tray icon was missing. Now a second launch surfaces the existing instance's
        // settings window and exits, which is what clicking a running app should do.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            commands::show_settings(app);
        }))
        .manage(Runner::default())
        .manage(HotkeyState::default())
        .manage(status::LastFixState::default())
        .manage(status::PreviewGate::default())
        .manage(status::PendingNotice::default())
        .manage(status::TrayState::default())
        .plugin(tauri_plugin_clipboard_manager::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, sc, event| {
                    // Only on press, and only for the shortcut we currently hold: the handler
                    // also fires on release, which would run every fix twice.
                    if event.state() != ShortcutState::Pressed {
                        return;
                    }
                    if app.state::<HotkeyState>().current() != Some(*sc) {
                        return;
                    }
                    let app = app.clone();
                    // Off the UI thread — the model call blocks for seconds.
                    std::thread::spawn(move || fire(app));
                })
                .build(),
        )
        .plugin(tauri_plugin_opener::init())
        // In-app "Check for updates" (Settings → General). Update bundles are verified against
        // the public key in tauri.conf.json before install.
        .plugin(tauri_plugin_updater::Builder::new().build())
        // A background utility that dies on reboot is not really installed. Registered here
        // but only ENABLED on the user's say-so from Settings — silently adding yourself to
        // a person's login items is the kind of thing that gets an app uninstalled.
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            Some(vec!["--autostart"]),
        ))
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::save_settings,
            commands::pause_hotkey,
            commands::resume_hotkey,
            commands::has_api_key,
            commands::set_api_key,
            status::app_status,
            status::open_accessibility_settings,
            status::accessibility_status,
            status::get_onboarding,
            status::set_onboarding,
            status::reset_onboarding,
            status::preview_fix,
            commands::get_autostart,
            commands::set_autostart,
            status::dismiss_notice,
            commands::verify_api_key,
            commands::window_chrome,
            commands::restart_app,
            crash::crash_report,
            crash::dismiss_crash_report,
            crash::diagnostics_preview,
            crash::report_frontend_error,
            manual_update::check_manual_update,
        ])
        .setup(|app| {
            let handle = app.handle().clone();
            crash::start_session();
            diagnostics::set_phase("startup");
            commands::migrate_legacy_autostart(&handle);

            // A menu-bar utility: no Dock icon, and showing the pill must not activate the app
            // (which would raise the settings window over whatever the user is typing in).
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            // Start hidden, always. A visible webview holds keyboard focus, and the synthetic
            // Ctrl+C then goes to our own window instead of the user's — that cost half of
            // phase 0. The tray is how the window is opened.
            flog!(
                "starting v{} · log file {}",
                app.package_info().version,
                log::path().map(|p| p.display().to_string()).unwrap_or_else(|| "unavailable".into())
            );
            pill::prewarm(&handle);

            if let Some(w) = app.get_webview_window("main") {
                let _ = w.hide();
                // Closing the settings window must not quit a background utility.
                let h = handle.clone();
                w.on_window_event(move |e| {
                    if let WindowEvent::CloseRequested { api, .. } = e {
                        api.prevent_close();
                        if let Some(w) = h.get_webview_window("main") {
                            let _ = w.hide();
                        }
                    }
                });
            }

            // Report rather than abort: without a tray icon the hotkey still works, and
            // killing the app over a missing indicator would be worse. But say so loudly —
            // "no tray icon and no explanation" is exactly the state that wasted a debugging
            // round, because the app looked dead when it was running fine.
            let mut tray_failed = false;
            match build_tray(&handle) {
                Ok(()) => flog!("tray icon registered"),
                Err(e) => {
                    crash::report_event("tray_failed");
                    app.state::<status::TrayState>().0.store(false, std::sync::atomic::Ordering::Relaxed);
                    // `tray_ok` is false only when tray creation actually ERRORS (e.g. a missing
                    // library). On GNOME without the AppIndicator extension creation usually
                    // succeeds and nothing displays it, so that common case is not detected.
                    tray_failed = true;
                    flog!(
                        "NO TRAY ICON: {e}\n\
                         the hotkey still works; open settings with: Sparkpen (again)"
                    )
                }
            }

            // One-time upgrade from a version that had the Sparkpen service. A user who was on it
            // gets a notice, and the window opens so they can add a key.
            let migrated = Settings::migrate_removed_service(&secrets::lookup);
            if migrated.is_some() {
                secrets::forget_old_session();
            }
            let notice = migrated.and_then(|m| m.notice);
            if let Some(n) = notice {
                *app.state::<status::PendingNotice>().0.lock().unwrap_or_else(|e| e.into_inner()) = Some(n.text());
            }
            let s = Settings::load().sanitized();
            diagnostics::set_provider(s.provider);
            if let Err(e) = app.state::<HotkeyState>().rebind(&handle, &s.hotkey) {
                crash::report_event("hotkey_register_failed");
                flog!("{e}");
                // Fall back to the default so the app is never left with no hotkey at all.
                let d = Settings::default().hotkey;
                if s.hotkey != d {
                    if let Err(e) = app.state::<HotkeyState>().rebind(&handle, &d) {
                        flog!("fallback hotkey failed too: {e}");
                    } else {
                        flog!("using the default {d} instead");
                    }
                }
            }

            let input_ok = input::dependencies_ok();
            if let Err(e) = &input_ok {
                // Wayland is a known, expected "no", not a fault: keep it out of the real failures.
                crash::report_event(if input::is_wayland() { "wayland_session" } else { "input_unavailable" });
                flog!("input unavailable: {e}");
            }
            app.manage(status::StartupInput(input_ok.is_ok()));
            flog!(
                "ready — {} · provider {:?} · model {} · max {} concurrent",
                hotkey::pretty(&s.hotkey),
                s.provider,
                s.model_for_provider(),
                settings::MAX_CONCURRENT
            );
            if !secrets::has(s.provider) {
                flog!("no API key saved for {:?} — add one in Settings", s.provider);
            }

            if let Some(mode) = crate::env::var("TEST_CRASH") {
                let h = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(3));
                    crash::test_crash(&h, &mode);
                });
            }
            diagnostics::set_phase("idle");

            // The welcome flow is finished or skipped, or a real fix already worked: stay quiet.
            // A broken tray also opens the window, so the user is never left with no entry
            // point. Not at autostart, though: that would steal focus at every login. (Autostart
            // entries created before this change lack the `--autostart` arg until the user
            // toggles Open at login.)
            let autostarted = std::env::args().any(|a| a == "--autostart");
            let want_show = (tray_failed && !autostarted) || notice.is_some() || !(s.onboarded || s.onboarding_done);
            if want_show && crate::env::var("TEST_FIX").is_none() {
                // Showing a window from `setup` is a no-op on macOS: the run loop has not
                // started yet. Wait a moment, then show it.
                let h = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(700));
                    commands::show_settings(&h);
                });
            }

            // SPARKPEN_TEST_FIX (or the old FIXGRAMMAR_TEST_FIX) runs one fix on a timer, not a keypress, so the
            // whole loop can be exercised by a script with no human at the keyboard.
            if crate::env::var("TEST_FIX").is_some() {
                let h = handle.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_secs(2));
                    fire(h);
                    // Let the pill live out its hold-and-close. Exiting the instant the fix
                    // returns kills the thread that dismisses the overlay, leaving an orphan
                    // window — which a harness then reports as "the pill never closes". That
                    // false failure cost three debugging rounds; do not shorten this.
                    std::thread::sleep(std::time::Duration::from_secs(6));
                    crash::clean_exit();
                    std::process::exit(0);
                });
                flog!("TEST MODE — running one fix in 2s");
            }

            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building tauri application")
        .run(|_app, event| match event {
            tauri::RunEvent::Exit => crash::clean_exit(),
            // Double-clicking Sparkpen in Applications (or Spotlight, or `open -a`) while it is
            // already running does not start a second copy on macOS, so the single-instance
            // plugin never fires. Finder sends a "reopen" instead. Without this, an app with no
            // Dock icon and a hidden window looks like it did nothing, and the only way back in
            // was the menu-bar star (which can be hidden behind the notch).
            #[cfg(target_os = "macos")]
            tauri::RunEvent::Reopen { .. } => {
                flog!("reopen requested · showing settings");
                commands::show_settings(_app);
            }
            _ => {}
        });
}

#[cfg(test)]
mod command_scope_tests {
    use std::collections::BTreeSet;

    /// The three places that must list the same app commands: the app manifest (`build.rs`),
    /// `generate_handler!` (`lib.rs`) and the main window's grants (`capabilities/default.json`).
    /// A command missing from the manifest is unscoped; one missing from the capability is
    /// refused at runtime with "not allowed". Both are silent until someone clicks the button.
    #[test]
    fn manifest_handler_and_capability_list_the_same_commands() {
        let build = include_str!("../build.rs");
        let lib = include_str!("lib.rs");
        let cap = include_str!("../capabilities/default.json");

        let manifest: BTreeSet<String> = build
            .split("COMMANDS: &[&str] = &[")
            .nth(1)
            .and_then(|s| s.split("];").next())
            .expect("COMMANDS list in build.rs")
            .lines()
            .filter_map(|l| l.trim().strip_prefix('"')?.split('"').next().map(str::to_string))
            .collect();

        let handler: BTreeSet<String> = lib
            .split("generate_handler![")
            .nth(1)
            .and_then(|s| s.split("])").next())
            .expect("generate_handler! in lib.rs")
            .split(',')
            .filter_map(|p| p.trim().rsplit("::").next().filter(|n| !n.is_empty()).map(str::to_string))
            .collect();

        let json: serde_json::Value = serde_json::from_str(cap).expect("default.json parses");
        let granted: BTreeSet<String> = json["permissions"]
            .as_array()
            .expect("permissions array")
            .iter()
            .filter_map(|p| p.as_str()?.strip_prefix("allow-").map(|n| n.replace('-', "_")))
            // `core:window:allow-*` entries are plugin permissions, not app commands.
            .collect();

        assert!(manifest.len() > 20, "parsed too few commands from build.rs: {manifest:?}");
        assert_eq!(manifest, handler, "build.rs COMMANDS and generate_handler! differ");
        assert_eq!(manifest, granted, "build.rs COMMANDS and capabilities/default.json differ");
    }

    /// The pill window may grant nothing from the app but the frontend-error report.
    #[test]
    fn pill_capability_grants_only_the_error_report() {
        let cap = include_str!("../capabilities/pill.json");
        let json: serde_json::Value = serde_json::from_str(cap).expect("pill.json parses");
        let app: Vec<&str> = json["permissions"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|p| p.as_str())
            .filter(|p| p.starts_with("allow-"))
            .collect();
        assert_eq!(app, ["allow-report-frontend-error"]);
    }
}
