//! Diagnostics shared by crash reporting and the "Report a problem" form.
//!
//! The rule everywhere in here: only allow-listed, typed fields leave this module. Free text
//! (panic messages, error strings) is reduced to a fixed template or replaced by
//! `<redacted, N chars>`. Nothing here may call `flog!` — the panic hook uses it, and the log
//! mutex may already be held by the panicking thread.

use std::any::Any;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use serde::Serialize;
use serde_json::{json, Map, Value};

use crate::provider::ProviderKind;

/// Hard cap on one serialized report, so it stays readable in an issue.
pub const MAX_REPORT_BYTES: usize = 16 * 1024;
const MAX_FRAMES: usize = 40;
const MAX_CRUMBS: usize = 20;
const MAX_FRAME_CHARS: usize = 200;

// ------------------------------------------------------------------ system info

#[derive(Clone)]
pub struct SysInfo {
    pub app_version: &'static str,
    pub git_sha: &'static str,
    pub channel: &'static str,
    pub os: &'static str,
    pub os_version: String,
    pub arch: &'static str,
    pub session_type: &'static str,
    pub desktop: &'static str,
}

static SYS: OnceLock<SysInfo> = OnceLock::new();
static STARTED: OnceLock<Instant> = OnceLock::new();

/// Compute once, outside any hook (it runs a process on macOS).
pub fn init() {
    let _ = STARTED.set(Instant::now());
    let _ = SYS.set(collect());
}

pub fn sys() -> SysInfo {
    SYS.get().cloned().unwrap_or_else(collect)
}

fn collect() -> SysInfo {
    SysInfo {
        app_version: env!("CARGO_PKG_VERSION"),
        git_sha: option_env!("SPARKPEN_GIT_SHA").unwrap_or("unknown"),
        channel: if cfg!(debug_assertions) { "dev" } else { "stable" },
        os: if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else {
            "other"
        },
        os_version: os_version(),
        arch: std::env::consts::ARCH,
        session_type: session_type(std::env::var("XDG_SESSION_TYPE").ok().as_deref()),
        desktop: desktop(std::env::var("XDG_CURRENT_DESKTOP").ok().as_deref()),
    }
}

fn os_version() -> String {
    let raw = if cfg!(target_os = "macos") {
        std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
    } else if cfg!(target_os = "windows") {
        windows_ver()
    } else {
        std::fs::read_to_string("/etc/os-release").ok().map(|s| {
            let get = |k: &str| {
                s.lines()
                    .find_map(|l| l.strip_prefix(k)?.strip_prefix('='))
                    .map(|v| v.trim_matches('"').to_string())
                    .unwrap_or_default()
            };
            format!("{} {}", get("ID"), get("VERSION_ID"))
        })
    };
    let v = raw.unwrap_or_default();
    // Digits, letters, dot, dash, underscore, space only; short.
    let ok: String = v.chars().filter(|c| c.is_ascii_alphanumeric() || " ._-".contains(*c)).take(32).collect();
    let ok = ok.trim().to_string();
    if ok.is_empty() {
        "unknown".into()
    } else {
        ok
    }
}

/// `10.0.22631` from `cmd /c ver`. Windows has no `sw_vers`; this avoids a heavier API binding.
#[cfg(target_os = "windows")]
fn windows_ver() -> Option<String> {
    use std::os::windows::process::CommandExt;
    // CREATE_NO_WINDOW: a console flash at startup would look like malware.
    let out = std::process::Command::new("cmd").args(["/c", "ver"]).creation_flags(0x0800_0000).output().ok()?;
    parse_windows_ver(&String::from_utf8_lossy(&out.stdout))
}

#[cfg(not(target_os = "windows"))]
fn windows_ver() -> Option<String> {
    None
}

/// "Microsoft Windows [Version 10.0.22631.4460]" → "10.0.22631" (the build, not the revision).
/// Locale-proof: the word before the number is translated ("version", "Versión", …) and the
/// output is in the OEM code page, so ignore every word and take the first dotted number.
#[cfg(any(target_os = "windows", test))]
fn parse_windows_ver(s: &str) -> Option<String> {
    s.split(|c: char| !(c.is_ascii_digit() || c == '.')).find_map(|tok| {
        let parts: Vec<&str> = tok.split('.').collect();
        (parts.len() >= 3 && parts.iter().all(|p| !p.is_empty())).then(|| parts[..3].join("."))
    })
}

pub fn session_type(v: Option<&str>) -> &'static str {
    match v.map(str::to_ascii_lowercase).as_deref() {
        Some("x11") => "x11",
        Some("wayland") => "wayland",
        _ => "unknown",
    }
}

pub fn desktop(v: Option<&str>) -> &'static str {
    const KNOWN: [&str; 8] = ["GNOME", "KDE", "XFCE", "MATE", "Cinnamon", "Unity", "LXQt", "Budgie"];
    let Some(v) = v else { return "unknown" };
    KNOWN.iter().copied().find(|k| v.to_ascii_lowercase().contains(&k.to_ascii_lowercase())).unwrap_or("other")
}

// ------------------------------------------------------------------ live state

static PROVIDER: AtomicU8 = AtomicU8::new(0);

const PROVIDER_NAMES: [&str; 5] = ["unknown", "anthropic", "openai", "gemini", "openrouter"];

pub fn set_provider(kind: ProviderKind) {
    let i = match kind {
        ProviderKind::Anthropic => 1,
        ProviderKind::OpenAi => 2,
        ProviderKind::Gemini => 3,
        ProviderKind::OpenRouter => 4,
    };
    PROVIDER.store(i, Ordering::Relaxed);
}

pub fn provider_name() -> &'static str {
    PROVIDER_NAMES.get(PROVIDER.load(Ordering::Relaxed) as usize).copied().unwrap_or("unknown")
}

static PHASE: AtomicU8 = AtomicU8::new(0);
const PHASE_NAMES: [&str; 6] = ["idle", "startup", "capture", "correct", "paste", "ui"];

pub fn set_phase(name: &'static str) {
    if let Some(i) = PHASE_NAMES.iter().position(|p| *p == name) {
        PHASE.store(i as u8, Ordering::Relaxed);
    }
}

pub fn phase_name() -> &'static str {
    PHASE_NAMES.get(PHASE.load(Ordering::Relaxed) as usize).copied().unwrap_or("idle")
}

pub fn uptime_s() -> u64 {
    STARTED.get().map(|s| s.elapsed().as_secs()).unwrap_or(0)
}

// ------------------------------------------------------------------ breadcrumbs

static CRUMBS: Mutex<Vec<(&'static str, u64)>> = Mutex::new(Vec::new());

/// Record a fixed code ("hotkey_pressed", "copy_done"…). `&'static str` on purpose: a crumb
/// can never carry runtime data such as text.
pub fn crumb(code: &'static str) {
    let ms = STARTED.get().map(|s| s.elapsed().as_millis() as u64).unwrap_or(0);
    if let Ok(mut g) = CRUMBS.lock() {
        if g.len() >= MAX_CRUMBS {
            g.remove(0);
        }
        g.push((code, ms));
    }
}

/// Last crumbs as `[code, ms_before_now]`. `try_lock` only: called from the panic hook.
fn crumbs_snapshot() -> Vec<Value> {
    let now = STARTED.get().map(|s| s.elapsed().as_millis() as u64).unwrap_or(0);
    match CRUMBS.try_lock() {
        Ok(g) => g.iter().map(|(c, ms)| json!([c, now.saturating_sub(*ms)])).collect(),
        Err(_) => Vec::new(),
    }
}

// ------------------------------------------------------------------ scrubbing

/// Anything that looks like personal data. Any hit means the string is dropped.
pub fn looks_sensitive(s: &str) -> bool {
    s.contains('@')
        || s.contains("/Users/")
        || s.contains("/home/")
        || s.contains("\\Users\\")
        || s.contains("AppData")
        || s.contains("sk-")
        || s.contains("eyJ")
        || s.contains("AIza")
        || has_ipv4(s)
}

fn has_ipv4(s: &str) -> bool {
    let b = s.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_digit() {
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.') {
                i += 1;
            }
            let parts: Vec<&str> = s[start..i].trim_matches('.').split('.').collect();
            if parts.len() == 4 && parts.iter().all(|p| !p.is_empty() && p.len() <= 3) {
                return true;
            }
        } else {
            i += 1;
        }
    }
    false
}

/// Keep only strings that pass the deny list; everything else becomes a placeholder.
pub fn safe(s: &str) -> String {
    if looks_sensitive(s) {
        format!("<redacted, {} chars>", s.chars().count())
    } else {
        s.to_string()
    }
}

/// Prefixes of std panic messages that are safe once cut: the rest of the message can quote
/// the data (`byte index 5 … of `SECRET`` is the classic).
const PANIC_TEMPLATES: [&str; 9] = [
    "byte index",
    "index out of bounds",
    "range end index",
    "range start index",
    "slice index starts at",
    "attempt to ",
    "called `Result::unwrap()` on an `Err` value",
    "called `Option::unwrap()` on a `None` value",
    "RefCell already",
];

pub fn scrub_panic_message(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&'static str>() {
        return safe(s);
    }
    if let Some(s) = payload.downcast_ref::<String>() {
        return match PANIC_TEMPLATES.iter().find(|t| s.starts_with(**t)) {
            Some(t) => t.trim_end().to_string(),
            None => format!("<redacted, {} chars>", s.chars().count()),
        };
    }
    "<redacted, non-string payload>".into()
}

/// Crate-relative path (`src/flow.rs`), `crate-1.2/src/x.rs` for dependencies, never a home dir.
pub fn scrub_location(file: &str) -> String {
    let f = file.replace('\\', "/");
    let out = if let Some(i) = f.find("registry/src/") {
        // …/registry/src/index.crates.io-<hash>/tao-0.30.0/src/x.rs
        f[i + "registry/src/".len()..].split_once('/').map_or("", |x| x.1).to_string()
    } else if f.starts_with("/rustc/") || f.contains("/rustlib/") || f.starts_with("library/") {
        "std".to_string()
    } else if let Some(i) = f.rfind("/src/").or(if f.starts_with("src/") { Some(0) } else { None }) {
        f[i..].trim_start_matches('/').to_string()
    } else {
        f.rsplit('/').next().unwrap_or("").to_string()
    };
    safe(&out)
}

/// Reduce a `Backtrace` Display string to own-crate frames plus bare crate names.
pub fn scrub_backtrace(bt: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last_own = false;
    for raw in bt.lines() {
        let line = raw.trim();
        if let Some((n, rest)) = line.split_once(": ") {
            if !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()) {
                let sym = strip_hash(rest.trim());
                let bare = sym.trim_start_matches('<');
                last_own = bare.starts_with("sparkpen_lib") || bare.starts_with("sparkpen::");
                // The hook itself is always on top of the stack; it says nothing about the bug.
                if sym.contains("crash::install") || sym.contains("panic_unwind") {
                    last_own = false;
                    continue;
                }
                let frame = if last_own {
                    safe(sym)
                } else {
                    // Third-party or std: the crate name only.
                    safe(bare.split("::").next().unwrap_or("?").split(' ').next().unwrap_or("?"))
                };
                if out.len() < MAX_FRAMES {
                    out.push(frame);
                }
                continue;
            }
        }
        if let Some(loc) = line.strip_prefix("at ") {
            if last_own {
                if let Some(prev) = out.last_mut() {
                    let (file, pos) = loc.rsplit_once(':').map_or((loc, ""), |(f, p)| {
                        // `file:line:col` → keep file and line.
                        match f.rsplit_once(':') {
                            Some((file, line)) if p.chars().all(|c| c.is_ascii_digit()) => (file, line),
                            _ => (f, p),
                        }
                    });
                    prev.push_str(&format!(" at {}:{}", scrub_location(file), pos));
                }
            }
        }
    }
    out
}

fn strip_hash(s: &str) -> &str {
    match s.rfind("::h") {
        Some(i) if s[i + 3..].len() == 16 && s[i + 3..].chars().all(|c| c.is_ascii_hexdigit()) => &s[..i],
        _ => s,
    }
}

// ------------------------------------------------------------------ the report

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Crash,
    UncleanExit,
    Event,
    Frontend,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Crash => "crash",
            Kind::UncleanExit => "unclean_exit",
            Kind::Event => "event",
            Kind::Frontend => "frontend",
        }
    }
}

/// Build a report from allow-listed parts. `message`, `location` and `frames` must already be
/// scrubbed. Anything over the size cap loses frames first, then breadcrumbs.
pub fn build(
    kind: Kind,
    thread: &str,
    message: Option<String>,
    location: Option<String>,
    frames: Vec<String>,
) -> String {
    let s = sys();
    let mut m = Map::new();
    m.insert("kind".into(), kind.as_str().into());
    m.insert("app_version".into(), s.app_version.into());
    m.insert("git_sha".into(), s.git_sha.into());
    m.insert("channel".into(), s.channel.into());
    m.insert("os".into(), s.os.into());
    m.insert("os_version".into(), safe(&s.os_version).into());
    m.insert("arch".into(), s.arch.into());
    m.insert("session_type".into(), s.session_type.into());
    m.insert("desktop".into(), s.desktop.into());
    m.insert("provider_kind".into(), provider_name().into());
    m.insert("thread".into(), safe(thread).chars().take(40).collect::<String>().into());
    m.insert("phase".into(), phase_name().into());
    m.insert("uptime_s".into(), uptime_s().into());
    m.insert("occurred_at".into(), now_s().into());
    if let Some(msg) = message {
        m.insert("message".into(), safe(&msg).chars().take(200).collect::<String>().into());
    }
    if let Some(loc) = location {
        m.insert("location".into(), loc.into());
    }
    // Each frame is cut, so one long generic symbol cannot crowd out the rest.
    m.insert(
        "frames".into(),
        frames
            .into_iter()
            .take(MAX_FRAMES)
            .map(|f| Value::from(safe(&f).chars().take(MAX_FRAME_CHARS).collect::<String>()))
            .collect(),
    );
    m.insert("breadcrumbs".into(), Value::Array(crumbs_snapshot()));

    let mut json = Value::Object(m).to_string();
    // Shrink until it fits: frames, then breadcrumbs.
    for key in ["frames", "breadcrumbs"] {
        if json.len() <= MAX_REPORT_BYTES {
            break;
        }
        let mut v: Value = serde_json::from_str(&json).unwrap_or(Value::Null);
        if let Some(o) = v.as_object_mut() {
            o.insert(key.into(), Value::Array(vec![]));
        }
        json = v.to_string();
    }
    json
}

pub fn now_s() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

// ------------------------------------------------------------------ preview (shared UI)

#[derive(Serialize, Clone)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub value: String,
}

/// Exactly what "Copy diagnostics" and "Report a problem" show and share. Ordered for display.
pub fn preview(last_fix_status: Option<&str>, last_fix_age_s: Option<u64>) -> Vec<Field> {
    let s = sys();
    let f = |key, label, value: String| Field { key, label, value };
    let mut v = vec![
        f("app_version", "App version", s.app_version.to_string()),
        f("os", "System", format!("{} {}", s.os, s.os_version)),
        f("arch", "Architecture", s.arch.to_string()),
    ];
    if s.os == "linux" {
        v.push(f("session", "Session", format!("{} / {}", s.session_type, s.desktop)));
    }
    v.push(f("provider_kind", "Provider", provider_name().to_string()));
    if let Some(st) = last_fix_status {
        let age = last_fix_age_s.map(|a| format!(", {a}s ago")).unwrap_or_default();
        v.push(f("last_result", "Last fix", format!("{st}{age}")));
    }
    v.push(f("uptime_s", "Running for", format!("{}s", uptime_s())));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_version_is_the_build_number() {
        assert_eq!(
            parse_windows_ver("\r\nMicrosoft Windows [Version 10.0.22631.4460]\r\n").as_deref(),
            Some("10.0.22631")
        );
        assert_eq!(parse_windows_ver("Microsoft Windows [Version 10.0.19045]").as_deref(), Some("10.0.19045"));
        assert_eq!(parse_windows_ver("Microsoft Windows [version 10.0.19045.3803]").as_deref(), Some("10.0.19045"));
        assert_eq!(parse_windows_ver("Microsoft Windows [Versi\u{fffd}n 10.0.22631.1]").as_deref(), Some("10.0.22631"));
        for bad in ["", "Microsoft Windows", "[Version abc]", "[Version 10.0]"] {
            assert_eq!(parse_windows_ver(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn long_frames_are_cut() {
        init();
        let long = format!("sparkpen_lib::{}", "a::".repeat(100));
        let r = build(Kind::Crash, "t", None, None, vec![long]);
        let v: Value = serde_json::from_str(&r).unwrap();
        assert!(v["frames"][0].as_str().unwrap().chars().count() <= MAX_FRAME_CHARS);
    }

    #[test]
    fn deny_list() {
        for s in ["a@b.co", "/Users/jo/x", "/home/jo", "sk-abc", "eyJhbGci", "host 10.0.0.1 x", "1.2.3.4", "AIzaSyABC"]
        {
            assert!(looks_sensitive(s), "{s}");
        }
        for s in ["src/flow.rs", "v0.2.2", "1.2.3", "byte index"] {
            assert!(!looks_sensitive(s), "{s}");
        }
    }

    #[test]
    fn panic_templates_cut_the_data() {
        let boxed: Box<dyn Any + Send> = Box::new(
            "byte index 5 is not a char boundary; it is inside 'é' (bytes 4..6) of `SECRET-TEXT-é`".to_string(),
        );
        let m = scrub_panic_message(&*boxed);
        assert_eq!(m, "byte index");
        let boxed: Box<dyn Any + Send> =
            Box::new("called `Result::unwrap()` on an `Err` value: Key(\"sk-live-123\")".to_string());
        assert!(!scrub_panic_message(&*boxed).contains("sk-"));
        let boxed: Box<dyn Any + Send> = Box::new("custom failure with SECRET".to_string());
        assert_eq!(scrub_panic_message(&*boxed), "<redacted, 26 chars>");
        let boxed: Box<dyn Any + Send> = Box::new("static message");
        assert_eq!(scrub_panic_message(&*boxed), "static message");
    }

    #[test]
    fn locations_never_carry_a_home_dir() {
        assert_eq!(scrub_location("src/flow.rs"), "src/flow.rs");
        assert_eq!(scrub_location("/Users/jo/me/proj/v2/src-tauri/src/flow.rs"), "src/flow.rs");
        assert_eq!(
            scrub_location("/Users/jo/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/tao-0.30.0/src/x.rs"),
            "tao-0.30.0/src/x.rs"
        );
        assert_eq!(scrub_location("/rustc/abc/library/core/src/str/mod.rs"), "std");
    }

    #[test]
    fn backtrace_keeps_own_frames_and_bare_crate_names() {
        let bt = "   0: sparkpen_lib::flow::run::h0123456789abcdef\n             at /Users/jo/p/v2/src-tauri/src/flow.rs:10:5\n   1: tao::platform::run\n             at /Users/jo/.cargo/registry/src/index.crates.io-1/tao-0.3/src/a.rs:1:1\n   2: std::rt::lang_start\n";
        let f = scrub_backtrace(bt);
        assert_eq!(f, vec!["sparkpen_lib::flow::run at src/flow.rs:10", "tao", "std"]);
        assert!(f.iter().all(|x| !looks_sensitive(x)));
    }

    #[test]
    fn report_has_no_free_text_and_fits() {
        init();
        crumb("hotkey_pressed");
        let r = build(Kind::Crash, "main", Some("byte index".into()), Some("src/a.rs:1".into()), vec!["x".into(); 500]);
        assert!(r.len() <= MAX_REPORT_BYTES);
        let v: Value = serde_json::from_str(&r).unwrap();
        assert_eq!(v["kind"], "crash");
        assert!(v["frames"].as_array().unwrap().len() <= MAX_FRAMES);
        assert!(!looks_sensitive(&r.replace("\"git_sha\"", "")), "{r}");
    }

    #[test]
    fn env_values_are_allow_listed() {
        assert_eq!(session_type(Some("X11")), "x11");
        assert_eq!(session_type(Some("weird")), "unknown");
        assert_eq!(desktop(Some("ubuntu:GNOME")), "GNOME");
        assert_eq!(desktop(Some("MyCustomDE")), "other");
    }
}
