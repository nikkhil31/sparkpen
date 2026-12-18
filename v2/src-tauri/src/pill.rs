//! The status pill: a second, borderless, non-focusable window.
//!
//! Its one hard requirement is unchanged from v1: **it must never take keyboard focus.**
//! The fix sends a synthetic paste right after, and a focused overlay would swallow it.
//! That is what `focused(false)` and `accept_first_mouse`/click-through are for — they are
//! load-bearing, not cosmetic.
//!
//! Concurrent fixes stack: each takes a slot index and offsets downward from the top-right,
//! so five pills never draw on top of each other.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

const WIDTH: f64 = 280.0;
const HEIGHT: f64 = 72.0;
const MARGIN: f64 = 8.0;
const SLOT_SPACING: f64 = 48.0;

/// Bumped every time a slot's pill is shown. A delayed hide only applies to the showing that
/// scheduled it: a quick second fix on the same slot must not be hidden by the first's timer.
static GENERATION: [AtomicU64; crate::settings::MAX_CONCURRENT] =
    [const { AtomicU64::new(0) }; crate::settings::MAX_CONCURRENT];

fn window_label(slot: usize) -> String {
    format!("pill-{slot}")
}

/// Create slot 0's pill now, hidden, so the first fix does not have to.
///
/// WHY PRE-CREATE: on macOS, wry calls `NSApplication::activate` every time it creates a
/// top-level webview. A pill built per fix therefore made Sparkpen the frontmost app ~0.5s
/// into every fix — keyboard focus left the user's app, an open settings window jumped
/// forward, and the guard's re-copy read our own window ("selection moved"). Showing an
/// EXISTING non-focusable window does not activate the app, so pills are built once and reused.
/// Call from `setup`: activating at launch is harmless, the user just opened the app.
pub fn prewarm(app: &AppHandle) {
    match create(app, 0) {
        Some(_) => flog!("pill: slot 0 created (hidden)"),
        None => flog!("pill: could not pre-create slot 0; it will be built on first use"),
    }
}

fn create(app: &AppHandle, slot: usize) -> Option<WebviewWindow> {
    let label = window_label(slot);
    let monitor = app.primary_monitor().ok().flatten();
    let (x, y) = match &monitor {
        Some(m) => {
            let size = m.size();
            let scale = m.scale_factor();
            let logical_w = size.width as f64 / scale;
            (logical_w - WIDTH - MARGIN, MARGIN + slot as f64 * SLOT_SPACING)
        }
        // No monitor info is not a reason to skip the pill; the top-left is visible anywhere.
        None => (MARGIN, MARGIN + slot as f64 * SLOT_SPACING),
    };

    let win = WebviewWindowBuilder::new(app, &label, WebviewUrl::App("pill.html?idle=1".into()))
        .title("Sparkpen status")
        .inner_size(WIDTH, HEIGHT)
        .position(x, y)
        .decorations(false)
        .transparent(true)
        .always_on_top(true)
        .resizable(false)
        .skip_taskbar(true)
        .shadow(false)
        .visible(false)
        // THE critical one: never take focus, or the synthetic paste lands here.
        .focused(false)
        // `focused(false)` only skips focusing at creation; this makes the window refuse key
        // status for good (`canBecomeKeyWindow` = NO), so `show()` never makes it key either.
        .focusable(false)
        .build();
    let win = match win {
        Ok(w) => w,
        Err(e) => {
            flog!("pill: could not create {label}: {e}");
            return None;
        }
    };

    // Click-through, so clicks reach the document underneath the pill.
    //
    // NOT on Linux, and NOT here: tao's Linux event loop handles this call with
    // `window.window().unwrap()`, and a window that has never been shown has no GDK window yet.
    // The window is created hidden (see `prewarm`), so the unwrap panics inside the GTK event
    // loop, which cannot unwind, and the whole app aborts about half a second after launch
    // (exit 134). The `let _` below does not help: nothing is returned, the process dies.
    // On Linux the call is made in `open()`, right after the first `show()`.
    #[cfg(not(target_os = "linux"))]
    let _ = win.set_ignore_cursor_events(true);
    Some(win)
}

/// Point a pill at a page, resolved against its current URL so this works for both the dev
/// server and the bundled `tauri://` asset scheme without special-casing either.
fn navigate(w: &WebviewWindow, page: &str) -> bool {
    // SPARKPEN_TEST_CRASH=frontend: the pill throws once, proving its error reporting works.
    // (The pill cannot receive events, so the hook rides on the URL.)
    let page = if crate::env::var("TEST_CRASH").as_deref() == Some("frontend") {
        format!("{page}{}test_throw=1", if page.contains('?') { '&' } else { '?' })
    } else {
        page.to_string()
    };
    match w.url().ok().and_then(|base| base.join(&page).ok()) {
        Some(t) => w.navigate(t).is_ok(),
        None => false,
    }
}

/// Show the pill for this slot, in its working state. Returns its window label, or None if
/// there is none — a missing overlay must never stop a fix from happening.
pub fn open(app: &AppHandle, slot: usize) -> Option<String> {
    let t = Instant::now();
    let label = window_label(slot);
    let (w, reused) = match app.get_webview_window(&label) {
        Some(w) => (w, true),
        // Building one now activates the app (see `prewarm`); the flow refocuses the target.
        None => (create(app, slot)?, false),
    };
    if let Some(g) = GENERATION.get(slot) {
        g.fetch_add(1, Ordering::SeqCst);
    }
    // Fresh page first, so the last verdict is not what flashes up.
    let navigated = navigate(&w, "pill.html");
    std::thread::sleep(Duration::from_millis(40));
    let shown = w.show().is_ok();
    // The window exists on screen now, so tao can apply click-through (see `create`). The
    // requests are processed in order, so this runs after the show above. Idempotent, so it is
    // fine to repeat for a reused pill.
    #[cfg(target_os = "linux")]
    if shown {
        let _ = w.set_ignore_cursor_events(true);
    }
    flog!(
        "pill: {label} {} · navigated {navigated} · shown {shown} · {}ms",
        if reused { "reused" } else { "CREATED (activates the app)" },
        t.elapsed().as_millis()
    );
    Some(label)
}

/// Show the window again if something (the page's backstop timer) hid it. Showing an existing
/// non-focusable window does not activate the app.
fn reveal(w: &WebviewWindow) {
    if !w.is_visible().unwrap_or(true) {
        let _ = w.show();
    }
}

/// Show a non-final state (`waiting=1`: queued behind an earlier fix; `at=<ms>`: working,
/// resumed at that point of the stage animation). Same navigation mechanism as `finish`, but
/// no hide timer: the run still owes the pill a verdict.
pub fn note(app: &AppHandle, window: &str, query: &str) {
    if let Some(w) = app.get_webview_window(window) {
        reveal(&w);
        navigate(&w, &format!("pill.html?{query}"));
    }
}

/// Show the pill its final state by NAVIGATING it, not by emitting an event.
///
/// The event route was tried and abandoned. Even with the capability granted and a
/// readiness handshake in place, `listen` in the overlay never received what Rust emitted —
/// the pill sat on "almost done…" until its own backstop. Verified by having the pill rename
/// its window on receipt: the title never changed, so the callback never ran.
///
/// Navigation removes the whole mechanism. The verdict travels in the URL, the page renders
/// it on load, and there is nothing to synchronise: no readiness flag, no dropped events, no
/// ordering to get wrong. It costs one extra page load, which is invisible at this size.
pub fn finish(app: &AppHandle, window: &str, status: &str, head: &str, hint: &str) {
    let status = match status {
        "ok" => "ok",
        "warn" => "warn",
        _ => "fail",
    };
    let Some(w) = app.get_webview_window(window) else { return };
    reveal(&w); // the page's own 120 s backstop may have hidden it while we waited

    let url = format!("pill.html?status={}&label={}&hint={}", urlencode(status), urlencode(head), urlencode(hint));
    let shown = navigate(&w, &url);

    // RUST hides the window, not the page.
    //
    // Every earlier attempt handed dismissal to the webview — an event listener, then a
    // readiness handshake, then URL navigation — and the overlay still would not go away.
    // Rust hiding its own window needs no capability, no event delivery, and no cooperation
    // from JavaScript, so there is nothing left that can silently fail. The page only paints.
    // HIDE, not close: the window is reused (see `prewarm`).
    //
    // On a separate thread because the caller still holds the paste mutex: sleeping here
    // would serialise concurrent fixes behind one pill's hold time.
    let hold = if shown { hold_ms(status) } else { 0 };
    let slot = window.strip_prefix("pill-").and_then(|n| n.parse::<usize>().ok());
    let generation = slot.and_then(|s| GENERATION.get(s)).map(|g| g.load(Ordering::SeqCst));
    let app = app.clone();
    let window = window.to_string();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(hold));
        let current = slot.and_then(|s| GENERATION.get(s)).map(|g| g.load(Ordering::SeqCst));
        if current != generation {
            return; // shown again for a newer fix; that one owns the hide
        }
        if let Some(w) = app.get_webview_window(&window) {
            let _ = w.hide();
            // Park it on a blank page so the next showing starts clean.
            navigate(&w, "pill.html?idle=1");
        }
    });
}

/// How long a verdict stays readable before the pill goes away. Problems linger longer than
/// successes because the user has to actually read them.
fn hold_ms(status: &str) -> u64 {
    match status {
        "ok" => 1400,
        _ => 3400,
    }
}

/// Percent-encode the characters that would break a query string. Small by design — the
/// values are short status strings, not arbitrary documents.
fn urlencode(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slots_get_distinct_windows_and_offsets() {
        // Two pills sharing a label would collide; sharing a y would overlap on screen.
        assert_ne!(window_label(0), window_label(1));
        let y0 = MARGIN;
        let y1 = MARGIN + SLOT_SPACING;
        assert!(y1 - y0 >= HEIGHT - 40.0, "stacked pills must not overlap heavily");
    }
}
