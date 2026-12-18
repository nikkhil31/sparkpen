//! App log: every `flog!` line goes to stdout AND to a file.
//!
//! The file matters because an app opened from Finder has no terminal: its stdout goes
//! nowhere, so without this the installed build could not be debugged at all.
//!
//!   macOS: ~/Library/Logs/sparkpen/sparkpen.log  (also visible in Console.app)
//!   Linux: $XDG_STATE_HOME/sparkpen/sparkpen.log, else ~/.local/state/sparkpen/…
//!   Windows: %LOCALAPPDATA%\sparkpen\sparkpen.log (local, not roamed: it is a machine's own log)
//!
//! Metadata only — never log the user's text.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

/// Past this, the current file is moved to `sparkpen.log.1` (one generation kept).
const MAX_BYTES: u64 = 1024 * 1024;

static FILE: Mutex<Option<File>> = Mutex::new(None);

/// Log one line: `[sparkpen] <msg>` on stdout, `<UTC time> <msg>` in the file.
#[macro_export]
macro_rules! flog {
    ($($arg:tt)*) => {
        $crate::log::line(&format!($($arg)*))
    };
}

/// Folder holding the log and the crash queue.
pub fn state_dir() -> Option<PathBuf> {
    path()?.parent().map(PathBuf::from)
}

pub fn path() -> Option<PathBuf> {
    let dir = state_dir_for(
        if cfg!(target_os = "macos") {
            Os::Mac
        } else if cfg!(target_os = "windows") {
            Os::Windows
        } else {
            Os::Other
        },
        std::env::var_os("HOME").map(PathBuf::from),
        std::env::var_os("XDG_STATE_HOME").map(PathBuf::from),
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from),
    )?;
    Some(dir.join("sparkpen.log"))
}

#[derive(Clone, Copy)]
enum Os {
    Mac,
    Windows,
    Other,
}

/// Where the log and the crash queue live. Pure, so every platform's answer is unit-tested
/// on every machine. Windows has no `HOME`, which is why this cannot be one code path.
fn state_dir_for(
    os: Os,
    home: Option<PathBuf>,
    xdg_state: Option<PathBuf>,
    local_app_data: Option<PathBuf>,
) -> Option<PathBuf> {
    match os {
        Os::Windows => Some(local_app_data?.join("sparkpen")),
        Os::Mac => Some(home?.join("Library/Logs/sparkpen")),
        Os::Other => Some(xdg_state.or_else(|| home.map(|h| h.join(".local/state")))?.join("sparkpen")),
    }
}

pub fn line(msg: &str) {
    for l in msg.lines() {
        println!("[sparkpen] {l}");
    }
    let mut guard = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if guard.is_none() {
        *guard = open();
    }
    if let Some(f) = guard.as_mut() {
        let ts = timestamp();
        for l in msg.lines() {
            let _ = writeln!(f, "{ts} {l}");
        }
    }
}

fn open() -> Option<File> {
    let p = path()?;
    std::fs::create_dir_all(p.parent()?).ok()?;
    if std::fs::metadata(&p).map(|m| m.len() > MAX_BYTES).unwrap_or(false) {
        let _ = std::fs::rename(&p, p.with_extension("log.1"));
    }
    OpenOptions::new().create(true).append(true).open(p).ok()
}

/// `2026-11-17 09:41:05.123Z` — UTC, std only.
fn timestamp() -> String {
    let d = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    format_utc(d.as_secs() as i64, d.subsec_millis())
}

fn format_utc(secs: i64, ms: u32) -> String {
    let (days, sod) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    // Howard Hinnant's civil-from-days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}.{ms:03}Z", sod / 3600, (sod % 3600) / 60, sod % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_dir_per_platform() {
        let p = |s: &str| Some(PathBuf::from(s));
        assert_eq!(
            state_dir_for(Os::Windows, None, None, p("C:/Users/a/AppData/Local")),
            p("C:/Users/a/AppData/Local/sparkpen")
        );
        assert_eq!(state_dir_for(Os::Windows, p("/home/a"), None, None), None);
        assert_eq!(state_dir_for(Os::Mac, p("/Users/a"), None, None), p("/Users/a/Library/Logs/sparkpen"));
        assert_eq!(state_dir_for(Os::Other, p("/home/a"), None, None), p("/home/a/.local/state/sparkpen"));
        assert_eq!(state_dir_for(Os::Other, p("/home/a"), p("/x/state"), None), p("/x/state/sparkpen"));
        assert_eq!(state_dir_for(Os::Other, None, p("/x/state"), None), p("/x/state/sparkpen"));
        assert_eq!(state_dir_for(Os::Other, None, None, None), None);
    }

    #[test]
    fn formats_utc() {
        assert_eq!(format_utc(0, 0), "1970-01-01 00:00:00.000Z");
        assert_eq!(format_utc(1_795_427_465, 123), "2026-11-23 09:51:05.123Z");
        assert_eq!(format_utc(951_782_400, 7), "2000-02-29 00:00:00.007Z");
    }
}
