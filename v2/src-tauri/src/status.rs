//! What the settings window needs to know about the running app, and the safe "try it" path.
//!
//! Nothing here touches the clipboard or keyboard focus, and nothing records user text: the
//! last-fix record holds metadata only.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use tauri::State;

use crate::flow::Outcome;
use crate::hotkey::HotkeyState;
use crate::provider::{self, ProviderKind, Request};
use crate::settings::Settings;
use crate::text::valid_output;
use crate::{input, secrets};

/// Longest text the playground accepts: it costs the user money on every run.
const PREVIEW_MAX_CHARS: usize = 2000;

#[derive(Serialize, Clone)]
pub struct LastFix {
    /// `ok` | `warn` | `fail`
    pub status: String,
    pub head: String,
    pub hint: String,
    /// Unix milliseconds.
    pub at_ms: u64,
    pub elapsed_ms: u64,
    pub chars: usize,
}

impl LastFix {
    /// Metadata only — never the text itself.
    pub fn from_outcome(o: &Outcome, elapsed: Duration) -> Self {
        let (status, head, hint) = o.display();
        let chars = match o {
            Outcome::Fixed { text } => text.chars().count(),
            Outcome::TooLong { chars, .. } => *chars,
            _ => 0,
        };
        Self {
            status: status.into(),
            head,
            hint,
            at_ms: SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0),
            elapsed_ms: elapsed.as_millis() as u64,
            chars,
        }
    }
}

/// The most recent hotkey fix, in memory only.
#[derive(Default)]
pub struct LastFixState(pub Mutex<Option<LastFix>>);

/// Whether synthetic input worked at startup. Used to say "restart to apply" after the user
/// grants Accessibility while the app is already running (macOS only applies it on restart).
pub struct StartupInput(pub bool);

#[derive(Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Check {
    Ok,
    Missing,
    NotApplicable,
}

#[derive(Serialize)]
pub struct ProviderCheck {
    pub provider: ProviderKind,
    pub ready: bool,
    pub detail: String,
}

#[derive(Serialize)]
pub struct AppStatus {
    pub hotkey: String,
    pub hotkey_registered: bool,
    pub provider: ProviderKind,
    pub model: String,
    pub provider_checks: Vec<ProviderCheck>,
    pub accessibility: Check,
    /// True when Accessibility is granted now but was not at startup.
    pub needs_restart: bool,
    /// Why synthetic copy/paste cannot work (xdotool missing on Linux), if so.
    pub input_error: Option<String>,
    /// Linux only: the desktop is a Wayland session, where Sparkpen cannot work (needs X11).
    pub wayland: bool,
    /// False when the tray / menu-bar icon could not be created.
    pub tray_ok: bool,
    pub last_fix: Option<LastFix>,
    /// The sentence(s) the saved style adds to the prompt, so the UI never builds them itself.
    pub style_preview: String,
    pub notice: Option<String>,
    pub onboarded: bool,
}

fn provider_checks() -> Vec<ProviderCheck> {
    ProviderKind::OWN_KEY
        .into_iter()
        .map(|p| {
            let has = secrets::has(p);
            ProviderCheck { provider: p, ready: has, detail: if has { "key saved".into() } else { "no key".into() } }
        })
        .collect()
}

/// Whether the tray icon was created. A failed tray must not leave the app looking dead.
pub struct TrayState(pub std::sync::atomic::AtomicBool);

impl Default for TrayState {
    fn default() -> Self {
        Self(std::sync::atomic::AtomicBool::new(true))
    }
}

/// A one-time message after an upgrade, held until the UI dismisses it.
#[derive(Default)]
pub struct PendingNotice(pub Mutex<Option<String>>);

#[tauri::command]
pub fn dismiss_notice(notice: State<'_, PendingNotice>) {
    *notice.0.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

#[tauri::command]
pub async fn app_status(
    hotkeys: State<'_, HotkeyState>,
    last: State<'_, LastFixState>,
    startup: State<'_, StartupInput>,
    notice: State<'_, PendingNotice>,
    tray: State<'_, TrayState>,
) -> Result<AppStatus, String> {
    let s = Settings::load().sanitized();
    let hotkey_registered = hotkeys.current().is_some();
    let last_fix = last.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let startup_ok = startup.0;
    let checks = tauri::async_runtime::spawn_blocking(provider_checks).await.map_err(|e| e.to_string())?;

    let (accessibility, needs_restart) = match input::accessibility_trusted() {
        None => (Check::NotApplicable, false),
        Some(true) => (Check::Ok, !startup_ok),
        Some(false) => (Check::Missing, false),
    };
    #[cfg(target_os = "macos")]
    let input_error = None; // macOS is covered by `accessibility`
    #[cfg(not(target_os = "macos"))]
    let input_error = input::dependencies_ok().err();

    Ok(AppStatus {
        hotkey: s.hotkey.clone(),
        hotkey_registered,
        provider: s.provider,
        model: s.model_for_provider().to_string(),
        provider_checks: checks,
        accessibility,
        needs_restart,
        input_error,
        wayland: input::is_wayland(),
        tray_ok: tray.0.load(std::sync::atomic::Ordering::Relaxed),
        last_fix,
        style_preview: s.style_instruction(),
        notice: notice.0.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        onboarded: s.onboarded,
    })
}

// ---------------------------------------------------------------- onboarding

#[derive(Serialize)]
pub struct AccessibilityStatus {
    pub accessibility: Check,
    pub needs_restart: bool,
    /// The app macOS will list in Privacy & Security → Accessibility for this run: the `.app`
    /// we are in, or the terminal/IDE that launched us in development. `None` off macOS.
    pub launcher: Option<String>,
    /// True when this process runs from inside an `.app` bundle (a real install), whatever the
    /// bundle is called. False for `tauri dev` and off macOS.
    pub packaged: bool,
}

/// Cheap enough to poll while the permission step is showing: no keychain, no network.
#[tauri::command]
pub fn accessibility_status(startup: State<'_, StartupInput>) -> AccessibilityStatus {
    let (accessibility, needs_restart) = match input::accessibility_trusted() {
        None => (Check::NotApplicable, false),
        Some(true) => (Check::Ok, !startup.0),
        Some(false) => (Check::Missing, false),
    };
    AccessibilityStatus { accessibility, needs_restart, launcher: launcher_app(), packaged: is_packaged() }
}

/// `/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal` → `Terminal`.
#[cfg(any(target_os = "macos", test))]
fn app_name_from_path(path: &str) -> Option<String> {
    path.split('/').find_map(|part| part.strip_suffix(".app")).filter(|n| !n.is_empty()).map(str::to_string)
}

/// Whether the running binary sits inside a `.app` bundle.
fn is_packaged() -> bool {
    std::env::current_exe().map(|exe| exe_is_in_app_bundle(&exe.to_string_lossy())).unwrap_or(false)
}

fn exe_is_in_app_bundle(path: &str) -> bool {
    path.contains(".app/Contents/MacOS/")
}

/// Walk up the process tree to the first process that lives inside a `.app` bundle. macOS
/// grants Accessibility to that "responsible" app, not to the unbundled dev binary.
#[cfg(target_os = "macos")]
fn launcher_app() -> Option<String> {
    // The launcher never changes during a run, and finding it spawns `ps` up to ten times, so
    // do it once instead of on every poll of the permission screen.
    static LAUNCHER: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    LAUNCHER.get_or_init(find_launcher_app).clone()
}

#[cfg(target_os = "macos")]
fn find_launcher_app() -> Option<String> {
    use std::process::Command;
    if let Ok(exe) = std::env::current_exe() {
        if let Some(name) = app_name_from_path(&exe.to_string_lossy()) {
            return Some(name);
        }
    }
    let mut pid = std::process::id();
    for _ in 0..10 {
        let out = Command::new("ps").args(["-o", "ppid=,comm=", "-p", &pid.to_string()]).output().ok()?;
        let line = String::from_utf8_lossy(&out.stdout).trim().to_string();
        let (ppid, comm) = line.split_once(char::is_whitespace)?;
        if let Some(name) = app_name_from_path(comm.trim()) {
            return Some(name);
        }
        pid = ppid.trim().parse().ok().filter(|p| *p > 1)?;
    }
    None
}

#[cfg(not(target_os = "macos"))]
fn launcher_app() -> Option<String> {
    None
}

#[derive(Serialize)]
pub struct Onboarding {
    pub step: String,
    pub done: bool,
}

/// Done if the flow was finished or skipped, or if the user already got a real fix working
/// before the flow existed (`onboarded` with no step recorded): an upgrade must not push a
/// working setup back into the welcome. "Show welcome again" records a step, so it still works.
fn onboarding_is_done(s: &Settings) -> bool {
    s.onboarding_done || (s.onboarded && s.onboarding_step.is_empty())
}

#[tauri::command]
pub fn get_onboarding() -> Onboarding {
    let s = Settings::load().sanitized();
    Onboarding { done: onboarding_is_done(&s), step: s.onboarding_step }
}

#[tauri::command]
pub fn set_onboarding(step: String, done: bool) -> Result<(), String> {
    Settings::set_onboarding(&step, done)
}

/// "Show welcome again": start over without touching `onboarded` (a real fix did happen).
#[tauri::command]
pub fn reset_onboarding() -> Result<(), String> {
    Settings::set_onboarding("welcome", false)
}

#[tauri::command]
pub fn open_accessibility_settings() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        // The user clicked the button: this is the moment for the system dialog, and it is what
        // puts Sparkpen in the Accessibility list so there is something to switch on.
        input::request_accessibility();
        tauri_plugin_opener::open_url(
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility",
            None::<&str>,
        )
        .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("not needed on this platform".into())
    }
}

// ---------------------------------------------------------------- playground

#[derive(Serialize)]
pub struct Preview {
    pub fixed: String,
    pub elapsed_ms: u64,
    pub provider: ProviderKind,
    pub model: String,
    /// The style instruction that was applied, for "what got sent".
    pub style_applied: String,
}

/// One preview at a time. It deliberately does not claim a `Runner` slot, so it can never
/// block a real hotkey fix.
#[derive(Default)]
pub struct PreviewGate(AtomicBool);

fn check_preview_input(text: &str, max_chars: usize) -> Result<(), String> {
    if text.trim().is_empty() {
        return Err("type or paste some text first".into());
    }
    let limit = max_chars.min(PREVIEW_MAX_CHARS);
    let n = text.chars().count();
    if n > limit {
        return Err(format!("{n} characters is too long for a preview; the limit is {limit}"));
    }
    Ok(())
}

/// Correct `text` with the given (possibly unsaved) settings. Touches neither the clipboard
/// nor focus, so it is safe while the settings window is focused.
#[tauri::command]
pub async fn preview_fix(text: String, settings: Settings, gate: State<'_, PreviewGate>) -> Result<Preview, String> {
    let s = settings.sanitized();
    check_preview_input(&text, s.max_chars)?;
    if gate.0.swap(true, Ordering::SeqCst) {
        return Err("a preview is already running".into());
    }
    // Release the gate on every exit path, including a panic in the worker.
    struct Release<'a>(&'a AtomicBool);
    impl Drop for Release<'_> {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }
    let _release = Release(&gate.0);

    let started = Instant::now();
    let provider_kind = s.provider;
    let model = s.model_for_provider().to_string();
    let style = s.style_instruction();
    let timeout = Duration::from_secs(s.timeout_secs);
    let (t, m, st) = (text.clone(), model.clone(), style.clone());

    let fixed = tauri::async_runtime::spawn_blocking(move || {
        let key = secrets::get(provider_kind);
        let req = Request { text: &t, model: &m, timeout, api_key: key.as_deref(), style: &st };
        provider::correct(provider_kind, &req).map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?;
    let fixed = fixed?;

    if !valid_output(&text, &fixed) {
        return Err("unusable response".into());
    }
    // Not `mark_onboarded`: a playground run never exercised the hotkey path, so it does not
    // count as the first real fix.
    Ok(Preview {
        fixed,
        elapsed_ms: started.elapsed().as_millis() as u64,
        provider: provider_kind,
        model,
        style_applied: style,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn tray_state_defaults_to_ok() {
        assert!(super::TrayState::default().0.load(std::sync::atomic::Ordering::Relaxed));
    }

    use super::*;

    #[test]
    fn preview_rejects_empty_and_oversized_text() {
        assert!(check_preview_input("  \n", 5000).is_err());
        assert!(check_preview_input(&"a".repeat(2001), 5000).is_err());
        assert!(check_preview_input(&"a".repeat(2000), 5000).is_ok());
        // The user's own max_chars lowers the limit further.
        assert!(check_preview_input(&"a".repeat(200), 100).is_err());
    }

    #[test]
    fn an_already_working_setup_skips_the_welcome() {
        let mut s = Settings::default();
        assert!(!onboarding_is_done(&s), "a fresh install sees the welcome");
        s.onboarded = true; // a real fix worked before the flow existed
        assert!(onboarding_is_done(&s));
        s.onboarding_step = "welcome".into(); // "Show welcome again"
        assert!(!onboarding_is_done(&s));
        s.onboarding_done = true;
        assert!(onboarding_is_done(&s));
    }

    #[test]
    fn packaged_means_inside_an_app_bundle_whatever_it_is_called() {
        assert!(exe_is_in_app_bundle("/Applications/Sparkpen.app/Contents/MacOS/sparkpen"));
        assert!(exe_is_in_app_bundle("/Applications/fixgrammar.app/Contents/MacOS/sparkpen"));
        assert!(exe_is_in_app_bundle("/Users/me/Downloads/Sparkpen 2.app/Contents/MacOS/sparkpen"));
        assert!(!exe_is_in_app_bundle("/Users/me/p/v2/src-tauri/target/debug/sparkpen"));
    }

    #[test]
    fn launcher_name_comes_from_the_app_bundle_in_the_path() {
        assert_eq!(
            app_name_from_path("/System/Applications/Utilities/Terminal.app/Contents/MacOS/Terminal").as_deref(),
            Some("Terminal")
        );
        assert_eq!(
            app_name_from_path("/Applications/Visual Studio Code.app/Contents/MacOS/Electron").as_deref(),
            Some("Visual Studio Code")
        );
        assert_eq!(app_name_from_path("/usr/local/bin/node"), None);
        assert_eq!(app_name_from_path("/x/.app/y"), None);
    }

    #[test]
    fn last_fix_holds_metadata_never_text() {
        let o = Outcome::Fixed { text: "secret words".into() };
        let lf = LastFix::from_outcome(&o, Duration::from_millis(1234));
        let json = serde_json::to_string(&lf).unwrap();
        assert!(!json.contains("secret"));
        assert_eq!((lf.chars, lf.elapsed_ms, lf.status.as_str()), (12, 1234, "ok"));
    }
}
