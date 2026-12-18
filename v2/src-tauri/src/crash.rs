//! Crash and error reports. Nothing is ever uploaded.
//!
//! A panic hook writes a small allow-listed JSON file into `<state dir>/crashes`. After a real
//! crash the settings window offers to open a GitHub issue with that report filled in; the user
//! reads it and decides whether to post it. The hook must not log or load settings: it may run
//! while the log mutex is held.
//!
//! What may be in a report is decided in `diagnostics.rs`.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use tauri::{AppHandle, Manager, State, WebviewWindow};

use crate::diagnostics::{self as diag, Kind};
use crate::status::LastFixState;

const MAX_FILE_BYTES: u64 = 16 * 1024;
const KEEP_SECS: u64 = 7 * 24 * 3600;
const KEEP_FILES: usize = 20;
/// More frontend errors than this in one run are a loop, not news.
const MAX_FRONTEND_PER_RUN: u32 = 5;

static SEQ: AtomicU32 = AtomicU32::new(0);
static FRONTEND_COUNT: AtomicU32 = AtomicU32::new(0);

fn crash_dir() -> Option<PathBuf> {
    crate::log::state_dir().map(|d| d.join("crashes"))
}

fn marker_path() -> Option<PathBuf> {
    crate::log::state_dir().map(|d| d.join("running"))
}

// ------------------------------------------------------------------ writing

/// Atomic: write a temp file, then rename. No `flog!` here (see the module docs).
fn write_report(dir: &Path, json: &str) {
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    let name = format!("crash-{}-{}-{n:06}.json", diag::now_s(), std::process::id());
    let _ = fs::create_dir_all(dir);
    let tmp = dir.join(format!("{name}.tmp"));
    if let Ok(mut f) = fs::File::create(&tmp) {
        if f.write_all(json.as_bytes()).is_ok() {
            let _ = f.sync_all();
            let _ = fs::rename(&tmp, dir.join(name));
            return;
        }
    }
    let _ = fs::remove_file(&tmp);
}

/// First line of `run()`. Only installs the hook; the marker is `start_session`'s job, because
/// a second launch (which exits in the single-instance plugin) must not touch it.
pub fn install() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = crash_dir() {
            let thread = std::thread::current();
            let message = diag::scrub_panic_message(info.payload());
            let location = info.location().map(|l| format!("{}:{}", diag::scrub_location(l.file()), l.line()));
            let frames = diag::scrub_backtrace(&std::backtrace::Backtrace::force_capture().to_string());
            let json = diag::build(Kind::Crash, thread.name().unwrap_or("unnamed"), Some(message), location, frames);
            write_report(&dir, &json);
        }
        // The marker stays: a panic on a worker thread (every fix runs on one) leaves the app
        // running, and a later kill must still read as an unclean exit. `start_session` skips
        // the unclean-exit report when this run already wrote a crash file (same pid).
        previous(info);
    }));
}

/// Report a failure that is not a panic (Linux tray, hotkey, pill). A static code only.
pub fn report_event(code: &'static str) {
    if let Some(dir) = crash_dir() {
        let json = diag::build(Kind::Event, "event", Some(code.to_string()), None, vec![]);
        write_report(&dir, &json);
    }
}

// ------------------------------------------------------------------ run marker

/// Called from `.setup()`, which only the primary instance reaches. A marker left by a
/// different process means the last run did not exit cleanly.
pub fn start_session() {
    let (Some(m), Some(dir)) = (marker_path(), crash_dir()) else { return };
    if let Some(parent) = m.parent() {
        let _ = fs::create_dir_all(parent);
    }
    prune(&dir);
    if let Ok(prev) = fs::read_to_string(&m) {
        let prev = prev.trim().to_string();
        if prev != std::process::id().to_string() && !has_crash_from_pid(&dir, &prev) {
            let json = diag::build(Kind::UncleanExit, "main", None, None, vec![]);
            write_report(&dir, &json);
        }
    }
    let _ = fs::write(&m, std::process::id().to_string());
}

/// A crash file written by that run already explains it; no second report.
fn has_crash_from_pid(dir: &Path, pid: &str) -> bool {
    let needle = format!("-{pid}-");
    queued_files(dir)
        .iter()
        .any(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with("crash-") && n.contains(&needle)))
}

/// Nothing older than a week, and at most `KEEP_FILES` newest files, so the folder cannot grow
/// (an event can fire on every launch).
fn prune(dir: &Path) {
    let files = queued_files(dir);
    let excess = files.len().saturating_sub(KEEP_FILES);
    for (i, p) in files.iter().enumerate() {
        let old = fs::metadata(p)
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.elapsed().ok())
            .is_some_and(|d| d.as_secs() > KEEP_SECS);
        if i < excess || old {
            let _ = fs::remove_file(p);
        }
    }
}

/// Normal exit, restart and the test-mode exit all call this.
pub fn clean_exit() {
    if let Some(m) = marker_path() {
        let _ = fs::remove_file(m);
    }
}

// ------------------------------------------------------------------ queue

fn queued_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.filter_map(Result::ok).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json")).collect()
        })
        .unwrap_or_default();
    v.sort();
    v
}

pub fn delete_all() {
    if let Some(dir) = crash_dir() {
        let _ = fs::remove_dir_all(dir);
    }
}

/// The newest real crash report (not an unclean exit or an event), if one is waiting. Files are
/// named by time, so the last one in order is the newest.
fn latest_crash(dir: &Path) -> Option<String> {
    queued_files(dir)
        .iter()
        .rev()
        .filter(|p| fs::metadata(p).is_ok_and(|m| m.len() <= MAX_FILE_BYTES))
        .filter_map(|p| fs::read_to_string(p).ok())
        .find(|s| serde_json::from_str::<serde_json::Value>(s).is_ok_and(|v| v["kind"] == "crash"))
}

// ------------------------------------------------------------------ commands

/// Drives the "Sparkpen quit unexpectedly" prompt and fills the GitHub issue.
#[tauri::command]
pub fn crash_report() -> Option<String> {
    latest_crash(&crash_dir()?)
}

/// The user reported it or said no: either way, do not ask again.
#[tauri::command]
pub fn dismiss_crash_report() {
    delete_all();
}

/// The exact fields shown by "Copy diagnostics" and the Report a problem form.
#[tauri::command]
pub fn diagnostics_preview(last: State<'_, LastFixState>) -> Vec<diag::Field> {
    let guard = last.0.lock().unwrap_or_else(|e| e.into_inner());
    let (status, age) = match guard.as_ref() {
        Some(l) => {
            let now_ms = diag::now_s() * 1000;
            (Some(l.status.clone()), Some(now_ms.saturating_sub(l.at_ms) / 1000))
        }
        None => (None, None),
    };
    drop(guard);
    diag::preview(status.as_deref(), age)
}

/// Errors from the settings window or the pill. Everything is scrubbed HERE, not in the webview.
/// The error name survives (when it is a known JS one); the message never does.
#[tauri::command]
pub fn report_frontend_error(window: WebviewWindow, kind: String, name: String, stack: String) {
    if FRONTEND_COUNT.fetch_add(1, Ordering::Relaxed) >= MAX_FRONTEND_PER_RUN {
        return;
    }
    let Some(dir) = crash_dir() else { return };
    let json = diag::build(
        Kind::Frontend,
        window.label(),
        Some(scrub_js_message(&kind, &name)),
        Some(format!("webview:{}", window.label())),
        scrub_js_stack(&stack),
    );
    write_report(&dir, &json);
}

/// Only the kind and a known error name survive: the message itself is never kept (it can quote
/// data), and no length is added (it would split one bug into many crash groups).
pub fn scrub_js_message(kind: &str, name: &str) -> String {
    const NAMES: [&str; 6] = ["TypeError", "ReferenceError", "RangeError", "SyntaxError", "Error", "EvalError"];
    let name = NAMES.iter().find(|n| **n == name.trim()).copied().unwrap_or("Error");
    let kind = match kind {
        "error" | "unhandledrejection" | "boundary" | "pill" => kind,
        _ => "error",
    };
    format!("{kind}: {name}")
}

/// File names and line numbers only: `index-abc123.js:1:2`. A token must end in `.js`/`.mjs`
/// plus `:line:col`, so a message on the first line of a V8 stack cannot slip through.
pub fn scrub_js_stack(stack: &str) -> Vec<String> {
    stack
        .lines()
        .filter_map(|l| {
            let loc = l.trim().rsplit(['/', '(', ' ']).next()?.trim_end_matches(')');
            let (file, pos) = loc.split_once(".js:").or_else(|| loc.split_once(".mjs:"))?;
            let ok_file = !file.is_empty() && file.chars().all(|c| c.is_ascii_alphanumeric() || "-_.".contains(c));
            let ok_pos = pos.split(':').count() == 2
                && pos.split(':').all(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
            (ok_file && ok_pos).then(|| format!("{file}.js:{pos}"))
        })
        .take(10)
        .collect()
}

pub fn test_crash(app: &AppHandle, mode: &str) {
    match mode {
        "panic" => panic!("SPARKPEN_TEST_CRASH panic"),
        "event" => report_event("test_event"),
        "frontend" => {
            use tauri::Emitter;
            let _ = app.emit_to("main", "test-throw", ());
        }
        _ => crate::flog!("SPARKPEN_TEST_CRASH: unknown mode (panic | event | frontend)"),
    }
    let _ = app.get_webview_window("main");
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sparkpen-crash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn write_is_atomic_and_leaves_no_tmp() {
        let d = tmp("write");
        write_report(&d, "{\"kind\":\"crash\"}");
        let names: Vec<_> =
            fs::read_dir(&d).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 1, "{names:?}");
        assert!(names[0].ends_with(".json"));
    }

    // The leak tests the issue asks for: the hook's own scrubbing, end to end through `build`.
    #[test]
    fn panic_on_a_slice_of_user_text_does_not_leak() {
        diag::init();
        let secret = "SECRET-TEXT-é";
        let r = std::panic::catch_unwind(|| {
            let s = String::from(secret);
            let _ = &s[..13]; // inside the 2-byte é (bytes 12..14)
        })
        .unwrap_err();
        let msg = diag::scrub_panic_message(&*r);
        let json = diag::build(Kind::Crash, "t", Some(msg), None, vec![]);
        assert!(!json.contains("SECRET"), "{json}");
        assert!(!json.contains('é'), "{json}");
    }

    #[test]
    #[allow(clippy::unnecessary_literal_unwrap)]
    fn expect_over_an_error_with_a_key_does_not_leak() {
        diag::init();
        let r = std::panic::catch_unwind(|| {
            let e: Result<(), String> = Err("rejected key sk-test-ABC123 for user a@b.co".into());
            e.expect("provider call");
        })
        .unwrap_err();
        let json = diag::build(Kind::Crash, "t", Some(diag::scrub_panic_message(&*r)), None, vec![]);
        assert!(!json.contains("sk-test") && !json.contains("a@b.co") && !json.contains("ABC123"), "{json}");
    }

    #[test]
    fn js_errors_keep_the_name_not_the_message() {
        assert_eq!(scrub_js_message("error", "TypeError"), "error: TypeError");
        assert_eq!(scrub_js_message("boundary", "SECRET-TEXT"), "boundary: Error");
        assert_eq!(
            scrub_js_stack("at f (http://tauri.localhost/assets/index-abc.js:1:2)\nnoise"),
            vec!["index-abc.js:1:2"]
        );
    }

    #[test]
    fn only_a_real_crash_is_offered_and_the_newest_wins() {
        let d = tmp("latest");
        write_report(&d, "{\"kind\":\"event\"}");
        write_report(&d, "{\"kind\":\"unclean_exit\"}");
        assert_eq!(latest_crash(&d), None);
        write_report(&d, "{\"kind\":\"crash\",\"n\":1}");
        write_report(&d, "{\"kind\":\"crash\",\"n\":2}");
        assert!(latest_crash(&d).unwrap().contains("\"n\":2"));
    }

    #[test]
    fn prune_caps_the_folder() {
        let d = tmp("prune");
        for _ in 0..(KEEP_FILES + 5) {
            write_report(&d, "{\"kind\":\"event\"}");
        }
        prune(&d);
        assert_eq!(queued_files(&d).len(), KEEP_FILES);
    }

    #[test]
    fn a_crash_file_from_the_same_run_explains_the_marker() {
        let d = tmp("pid");
        write_report(&d, "{\"kind\":\"crash\"}");
        assert!(has_crash_from_pid(&d, &std::process::id().to_string()));
        assert!(!has_crash_from_pid(&d, "1"));
    }
}
