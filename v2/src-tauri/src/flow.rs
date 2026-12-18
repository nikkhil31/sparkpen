//! The fix itself: capture → correct → guarded paste.
//!
//! Concurrency shape, carried over from v1 and for the same reason: the clipboard and
//! keyboard focus are GLOBAL SINGLE RESOURCES, so two fixes running naively corrupt each
//! other — run A stages its result in the clipboard, run B overwrites it, and A's paste
//! lands B's text in A's window.
//!
//!   capture (mutex, ~0.4s) → correct (parallel, ~6s) → wait for turn → paste (mutex, ~0.6s)
//!
//! Only the slow phase is parallel, which is where all the wall-clock time is: three
//! selections finish in ~7s instead of ~20s.
//!
//! Pastes happen strictly in capture order (see `Turns`): a later fix never pastes before an
//! earlier one has had its turn, and each run re-verifies its own selection before pasting.
//! Fixes that cannot be placed are kept in a short list (`Runner::unplaced`), not one slot.
//!
//! Everything that touches the outside world (clipboard, keystrokes, focus, the model, the
//! pill) goes through the `Env` trait so the ordering can be unit-tested with fakes.

use std::collections::{BTreeSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use tauri::AppHandle;
use tauri_plugin_clipboard_manager::ClipboardExt;

use crate::input::{self, Combo};
use crate::provider::{self, ProviderError, ProviderKind, Request};
use crate::settings::Settings;
use crate::text::{split_whitespace, valid_output};

/// A sentinel, NOT an empty string.
///
/// Writing "" makes this process the X11 clipboard owner with empty content, and the
/// clipboard layer then keeps serving its own cached empty value — so the target app's copy
/// is never observed and every run reports "nothing selected". That cost most of phase 0.
const SENTINEL: &str = "\u{0}fixgrammar\u{0}";

/// How the fix ended. The UI turns this into the pill's state; the distinctions are the
/// difference between "retry" and "your text is safe but I could not place it".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    Fixed {
        text: String,
    },
    /// The selection changed while we worked, so nothing was pasted. The fix is in the
    /// clipboard and the user places it.
    SelectionMoved,
    TargetGone,
    NothingSelected,
    TooLong {
        chars: usize,
        max: usize,
    },
    Busy,
    Failed {
        reason: String,
    },
}

/// The paste shortcut as the user knows it on this platform.
fn paste_key() -> &'static str {
    if cfg!(target_os = "macos") {
        "Cmd+V"
    } else {
        "Ctrl+V"
    }
}

impl Outcome {
    /// (status, headline, hint) for the status pill.
    pub fn display(&self) -> (&'static str, String, String) {
        match self {
            Self::Fixed { .. } => ("ok", "fixed".into(), format!("{} to undo", paste_key())),
            Self::SelectionMoved => ("warn", "selection moved".into(), format!("{} to paste the fix", paste_key())),
            Self::TargetGone => ("warn", "target window is gone".into(), format!("{} to paste the fix", paste_key())),
            Self::NothingSelected => ("warn", "nothing selected".into(), "highlight some text first".into()),
            Self::TooLong { chars, max } => {
                ("warn", "selection too long".into(), format!("{chars} characters; the limit is {max}"))
            }
            Self::Busy => ("warn", "too many at once".into(), "wait for one to finish".into()),
            Self::Failed { reason } => ("fail", reason.clone(), "your text is untouched".into()),
        }
    }
}

/// How many unplaced fixes are remembered (oldest dropped first).
const UNPLACED_MAX: usize = 5;
/// How long an unplaced fix is kept in memory. After this it is forgotten, so the count in the
/// pill hint cannot go stale and corrected text does not linger.
const UNPLACED_TTL: Duration = Duration::from_secs(10 * 60);
/// Extra time, beyond the run's own timeout, to wait for earlier fixes before giving up.
#[cfg(not(test))]
const TURN_MARGIN: Duration = Duration::from_secs(15);
#[cfg(test)]
const TURN_MARGIN: Duration = Duration::from_millis(150);

/// The outside world, as the flow sees it. The real one is `AppEnv`; tests use a fake.
pub trait Env: Sync {
    fn clip_read(&self) -> String;
    fn clip_write(&self, text: &str);
    fn send(&self, combo: Combo) -> Result<(), String>;
    fn active_window(&self) -> Option<String>;
    fn focus_window(&self, id: &str) -> Result<(), String>;
    /// Our own bundle id: never re-activate ourselves.
    fn app_id(&self) -> String;
    /// Whether a window id from `active_window` is one of ours. On macOS the id is the bundle id
    /// itself; on Windows it is a window handle, so the real env asks the OS.
    fn is_own_window(&self, id: &str) -> bool {
        id == self.app_id()
    }
    /// The corrected text.
    fn correct(&self, kind: ProviderKind, req: &Request<'_>) -> Result<String, ProviderError>;
    fn pill_open(&self, slot: usize) -> Option<String>;
    /// Show a non-final pill state.
    fn pill_note(&self, window: &str, state: PillNote);
    fn pill_finish(&self, window: &str, status: &str, head: &str, hint: &str);
    fn sleep(&self, d: Duration) {
        std::thread::sleep(d);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillNote {
    /// Queued behind an earlier fix.
    Waiting,
    /// Our turn: verifying the selection and pasting.
    Placing,
}

struct AppEnv<'a>(&'a AppHandle);

impl Env for AppEnv<'_> {
    fn clip_read(&self) -> String {
        self.0.clipboard().read_text().unwrap_or_default()
    }
    fn clip_write(&self, text: &str) {
        let _ = self.0.clipboard().write_text(text);
    }
    fn send(&self, combo: Combo) -> Result<(), String> {
        input::send(combo)
    }
    fn active_window(&self) -> Option<String> {
        input::active_window()
    }
    fn focus_window(&self, id: &str) -> Result<(), String> {
        input::focus_window(id)
    }
    fn app_id(&self) -> String {
        self.0.config().identifier.clone()
    }
    fn is_own_window(&self, id: &str) -> bool {
        id == self.app_id() || input::is_own_window(id)
    }
    fn correct(&self, kind: ProviderKind, req: &Request<'_>) -> Result<String, ProviderError> {
        provider::correct(kind, req)
    }
    fn pill_open(&self, slot: usize) -> Option<String> {
        crate::pill::open(self.0, slot)
    }
    fn pill_note(&self, window: &str, state: PillNote) {
        crate::pill::note(
            self.0,
            window,
            match state {
                PillNote::Waiting => "waiting=1",
                // Resume the working animation at its last stage rather than "reading…".
                PillNote::Placing => "at=4000",
            },
        );
    }
    fn pill_finish(&self, window: &str, status: &str, head: &str, hint: &str) {
        crate::pill::finish(self.0, window, status, head, hint);
    }
}

/// Strict first-come-first-served turns for the paste step. A ticket is taken during capture
/// (under the clipboard lock, so ticket order is capture order) and released on drop, whatever
/// way the run ends, so an early failure can never jam the queue.
#[derive(Default)]
struct Turns {
    state: Mutex<TurnState>,
    cv: Condvar,
}

#[derive(Default)]
struct TurnState {
    next: u64,
    serving: u64,
    finished: BTreeSet<u64>,
}

struct Ticket {
    turns: Arc<Turns>,
    n: u64,
}

impl Turns {
    fn take(self: &Arc<Self>) -> Ticket {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let n = s.next;
        s.next += 1;
        Ticket { turns: self.clone(), n }
    }
}

impl Ticket {
    /// Block until every earlier ticket is finished, for at most `limit`. `on_wait` runs once,
    /// only if we must wait. `Ok(waited)`, or `Err(())` if the limit passed first (the caller
    /// then drops the ticket, which lets the runs behind it through).
    fn wait_turn(&self, limit: Duration, on_wait: impl FnOnce()) -> Result<bool, ()> {
        let mut s = self.turns.state.lock().unwrap_or_else(|e| e.into_inner());
        if s.serving == self.n {
            return Ok(false);
        }
        drop(s);
        on_wait();
        let deadline = Instant::now() + limit;
        s = self.turns.state.lock().unwrap_or_else(|e| e.into_inner());
        while s.serving != self.n {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return Err(());
            }
            s = self.turns.cv.wait_timeout(s, left).unwrap_or_else(|e| e.into_inner()).0;
        }
        Ok(true)
    }
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut s = self.turns.state.lock().unwrap_or_else(|e| e.into_inner());
        s.finished.insert(self.n);
        loop {
            let serving = s.serving;
            if !s.finished.remove(&serving) {
                break;
            }
            s.serving += 1;
        }
        self.turns.cv.notify_all();
    }
}

/// Shared state for concurrent fixes. Cloneable; one instance lives in Tauri's state.
#[derive(Clone)]
pub struct Runner {
    /// Held only across the short clipboard phases, never across the model call.
    /// One lock for every clipboard/keystroke sequence (capture, guard re-copy, paste).
    clip_lock: Arc<Mutex<()>>,
    /// Which pill slots are in use. Capped, so a stuck key cannot fan out into 40 paid calls,
    /// and a new run always takes the LOWEST FREE slot: with a plain counter, a run finishing
    /// out of order made the next one reuse a slot whose pill was still showing.
    slots: Arc<Mutex<[bool; crate::settings::MAX_CONCURRENT]>>,
    turns: Arc<Turns>,
    /// Corrected text that could not be placed, oldest first, with when it was kept. The newest
    /// is also on the clipboard. Memory only; entries expire after `UNPLACED_TTL`.
    unplaced: Arc<Mutex<VecDeque<(Instant, String)>>>,
}

impl Default for Runner {
    fn default() -> Self {
        Self {
            clip_lock: Arc::new(Mutex::new(())),
            slots: Arc::new(Mutex::new([false; crate::settings::MAX_CONCURRENT])),
            turns: Arc::new(Turns::default()),
            unplaced: Arc::new(Mutex::new(VecDeque::new())),
        }
    }
}

impl Runner {
    #[cfg(test)]
    pub fn in_flight(&self) -> usize {
        self.slots.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|b| **b).count()
    }

    /// Fixes that could not be placed (oldest first), at most `UNPLACED_MAX`.
    #[allow(dead_code)]
    pub fn unplaced(&self) -> Vec<String> {
        self.unplaced_at(Instant::now())
    }

    /// `unplaced` as of `now`, dropping what has expired.
    fn unplaced_at(&self, now: Instant) -> Vec<String> {
        let mut q = self.unplaced.lock().unwrap_or_else(|e| e.into_inner());
        q.retain(|(at, _)| now.saturating_duration_since(*at) < UNPLACED_TTL);
        q.iter().map(|(_, t)| t.clone()).collect()
    }

    fn keep_unplaced(&self, text: &str) -> usize {
        self.keep_unplaced_at(text, Instant::now())
    }

    fn keep_unplaced_at(&self, text: &str, now: Instant) -> usize {
        {
            let mut q = self.unplaced.lock().unwrap_or_else(|e| e.into_inner());
            q.push_back((now, text.to_string()));
            while q.len() > UNPLACED_MAX {
                q.pop_front();
            }
        }
        self.unplaced_at(now).len()
    }

    /// What the clipboard should hold when a run is done with it: the newest unplaced fix if
    /// one is held (the pill told the user to paste it), else `otherwise`. Without this a later
    /// run restoring its own original text silently destroyed the earlier fix.
    fn resting_clipboard(&self, otherwise: &str) -> String {
        self.unplaced_at(Instant::now()).pop().unwrap_or_else(|| otherwise.to_string())
    }

    /// Claim a concurrency slot, returning its index for pill stacking.
    ///
    /// A guard object rather than manual bookkeeping: v1 leaked slots when a run died
    /// holding one, and the cap then jammed permanently at 5 with no error anywhere.
    fn claim(&self) -> Option<SlotGuard> {
        let mut used = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let index = used.iter().position(|b| !*b)?;
        used[index] = true;
        Some(SlotGuard { slots: self.slots.clone(), index })
    }

    /// Run one fix against the real app, showing a status pill for its duration.
    pub fn run(&self, app: &AppHandle, settings: &Settings, credential: &dyn Fn() -> Option<String>) -> Outcome {
        self.run_with(&AppEnv(app), settings, credential)
    }

    /// Every exit path settles the pill, so an overlay can never be left on screen. The pill
    /// opens only AFTER the capture phase: creating a window while the synthetic Ctrl+C is in
    /// flight risks disturbing focus, and focus is the one thing this flow cannot afford to
    /// lose.
    ///
    /// `credential` is called only AFTER the selection has been captured: fetching it can mean a
    /// keychain prompt, and doing that first would let focus or
    /// the selection change before the synthetic copy.
    pub fn run_with(&self, env: &dyn Env, settings: &Settings, credential: &dyn Fn() -> Option<String>) -> Outcome {
        let Some(slot) = self.claim() else {
            return Outcome::Busy;
        };
        let slot_index = slot.index;
        let t0 = std::time::Instant::now();
        let ms = || t0.elapsed().as_millis();

        // ---------------- 1. capture (mutex) ----------------
        let (raw, lead, input, trail, target, ticket) = {
            let _g = self.clip_lock.lock().unwrap_or_else(|e| e.into_inner());
            // Taken under the lock: ticket order is capture order. Dropped on every exit.
            let ticket = self.turns.take();

            let target = env.active_window();
            flog!("fix[{slot_index}]: start · target {target:?} · {}ms", ms());
            let mut original = env.clip_read();
            if original == SENTINEL {
                original.clear(); // never restore our own marker
            }

            let raw = match copy_selection(env) {
                Ok(t) => t,
                // Before the pill exists, so there is nothing to settle.
                Err(e) => {
                    flog!("fix[{slot_index}]: copy failed: {e}");
                    return Outcome::Failed { reason: e };
                }
            };
            flog!("fix[{slot_index}]: captured {} chars · {}ms", raw.len(), ms());

            // Hand the clipboard straight back: it must not be held hostage across a ~6s
            // model call while other runs and the user are using it.
            env.clip_write(&self.resting_clipboard(&original));

            let (l, i, t) = split_whitespace(&raw);
            (raw.clone(), l.to_string(), i.to_string(), t.to_string(), target, ticket)
        };

        // The pill opens here: the capture is done, so creating a window can no longer
        // interfere with the copy, and every remaining path has something to report.
        let pill_window = env.pill_open(slot_index);
        // Showing the pill must leave the user's app in front. If it did not (a pill had to be
        // built just now, which activates the app), hand focus straight back so an open
        // settings window does not sit in front of the user's work for the whole model call.
        let front = env.active_window();
        let ours = front.as_deref().is_some_and(|f| env.is_own_window(f));
        flog!(
            "fix[{slot_index}]: pill up · front now {front:?}{} · {}ms",
            if ours { " (US — refocusing target)" } else { "" },
            ms()
        );
        if ours {
            if let Some(t) = target.as_deref() {
                let r = env.focus_window(t);
                flog!("fix[{slot_index}]: refocus {t} → {r:?} · front now {:?}", env.active_window());
            }
        }
        let settle = |o: Outcome, extra: Option<String>| -> Outcome {
            if let Some(w) = &pill_window {
                let (status, head, mut hint) = o.display();
                if let Some(x) = extra {
                    hint = x;
                }
                env.pill_finish(w, status, &head, &hint);
            }
            o
        };

        if input.is_empty() {
            return settle(Outcome::NothingSelected, None);
        }
        let chars = input.chars().count();
        if chars > settings.max_chars {
            return settle(Outcome::TooLong { chars, max: settings.max_chars }, None);
        }

        // ---------------- 2. correct (parallel, no lock) ----------------
        let style = settings.style_instruction();
        let api_key = credential();
        let req = Request {
            text: &input,
            model: settings.model_for_provider(),
            timeout: Duration::from_secs(settings.timeout_secs),
            api_key: api_key.as_deref(),
            style: &style,
        };
        let asked = std::time::Instant::now();
        let answer = env.correct(settings.provider, &req);
        flog!(
            "fix[{slot_index}]: provider {:?} {} in {}ms",
            settings.provider,
            match &answer {
                Ok(f) => format!("answered {} chars", f.len()),
                Err(e) => format!("failed ({e})"),
            },
            asked.elapsed().as_millis()
        );
        let fixed = match answer {
            Ok(f) => f,
            Err(e) => {
                let reason = match e {
                    ProviderError::Timeout(s) => format!("timed out after {s}s"),
                    other => other.to_string(),
                };
                return settle(Outcome::Failed { reason }, None);
            }
        };
        if !valid_output(&input, &fixed) {
            return settle(Outcome::Failed { reason: "unusable response".into() }, None);
        }
        let staged = format!("{lead}{fixed}{trail}");

        // ---------------- 3. wait for our turn ----------------
        // Strictly in capture order: an earlier fix pastes (or gives up) before this one starts
        // touching the clipboard and the selection.
        let limit = Duration::from_secs(settings.timeout_secs) + TURN_MARGIN;
        let waited = ticket.wait_turn(limit, || {
            flog!("fix[{slot_index}]: waiting for an earlier fix");
            if let Some(w) = &pill_window {
                env.pill_note(w, PillNote::Waiting);
            }
        });
        let Ok(waited) = waited else {
            // Dropping the ticket (on return) lets the runs behind us through.
            flog!("fix[{slot_index}]: gave up waiting for an earlier fix");
            return settle(Outcome::Failed { reason: "an earlier fix is taking too long".into() }, None);
        };
        if waited {
            flog!("fix[{slot_index}]: turn reached · {}ms", ms());
            if let Some(w) = &pill_window {
                env.pill_note(w, PillNote::Placing);
            }
        }

        // ---------------- 4. paste (mutex) ----------------
        let _g = self.clip_lock.lock().unwrap_or_else(|e| e.into_inner());

        // Could not place the fix: stash it (clipboard = newest, list = all recent) and say so.
        let unplaced = |o: Outcome| -> Outcome {
            env.clip_write(&staged);
            let n = self.keep_unplaced(&staged);
            let extra = (n > 1).then(|| format!("{} for the latest · {n} unplaced fixes", paste_key()));
            settle(o, extra)
        };

        let came_from = env.active_window();
        flog!("fix[{slot_index}]: paste step · front {came_from:?} · target {target:?} · {}ms", ms());
        if let Some(t) = target.as_deref().filter(|t| came_from.as_deref() != Some(*t)) {
            let r = env.focus_window(t);
            flog!("fix[{slot_index}]: refocus {t} → {r:?}");
            if r.is_err() {
                return unplaced(Outcome::TargetGone);
            }
        }

        // THE GUARD: re-copy the target's current selection and compare. Pasting is only
        // safe if the very same text is still selected — otherwise it lands at a cursor
        // position, in the wrong field, or over text the user has since changed.
        //
        // BOTH SIDES TRIMMED. Comparing a trimmed fresh copy against an untrimmed stored
        // value is what made v1 report "selection moved" on every single successful fix.
        let mut current = copy_selection(env).unwrap_or_default().trim().to_string();
        if current.is_empty() {
            // One retry for a slow or missed copy.
            current = copy_selection(env).unwrap_or_default().trim().to_string();
        }
        if current != input {
            // Metadata only, never the text.
            flog!(
                "guard: captured {} chars, re-copy {} chars, target {:?}, now in {:?}",
                input.len(),
                current.len(),
                target,
                came_from
            );
            restore_focus(env, came_from.as_deref(), target.as_deref());
            return unplaced(Outcome::SelectionMoved);
        }

        flog!("fix[{slot_index}]: guard ok · pasting · {}ms", ms());
        env.clip_write(&staged);
        if let Err(e) = env.send(Combo::Paste) {
            return settle(Outcome::Failed { reason: e }, None);
        }
        env.sleep(Duration::from_millis(200));

        // Leave the EXACT original in the clipboard, so Ctrl+V undoes the fix. Unless an
        // earlier fix is still waiting to be pasted by hand: that one must not be destroyed.
        env.clip_write(&self.resting_clipboard(&raw));
        // This run proved placing works again; older unplaced entries would only go stale.
        self.unplaced.lock().unwrap_or_else(|e| e.into_inner()).clear();
        restore_focus(env, came_from.as_deref(), target.as_deref());

        settle(Outcome::Fixed { text: fixed }, None)
    }
}

fn restore_focus(env: &dyn Env, came_from: Option<&str>, target: Option<&str>) {
    if let (Some(prev), Some(t)) = (came_from, target) {
        // Never re-activate ourselves: that raises the settings window over the user's app.
        if prev != t && !env.is_own_window(prev) {
            let _ = env.focus_window(prev);
        }
    }
}

/// Copy whatever is selected, by sending the copy combo and waiting for the clipboard.
///
/// Polls rather than sleeping once: apps answer a selection request at wildly different
/// speeds, and a single fixed guess is both too slow for GTK and too fast for Electron.
fn copy_selection(env: &dyn Env) -> Result<String, String> {
    env.clip_write(SENTINEL);
    env.send(Combo::Copy)?;

    for _ in 0..30 {
        env.sleep(Duration::from_millis(50));
        let t = env.clip_read();
        if t != SENTINEL && !t.is_empty() {
            return Ok(t);
        }
    }
    Ok(String::new()) // nothing was selected
}

struct SlotGuard {
    slots: Arc<Mutex<[bool; crate::settings::MAX_CONCURRENT]>>,
    index: usize,
}

impl Drop for SlotGuard {
    fn drop(&mut self) {
        self.slots.lock().unwrap_or_else(|e| e.into_inner())[self.index] = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::thread;

    #[test]
    fn slots_are_capped_and_released() {
        let r = Runner::default();
        let mut held = Vec::new();
        for i in 0..crate::settings::MAX_CONCURRENT {
            let g = r.claim().expect("slot within the cap must be granted");
            assert_eq!(g.index, i, "slot indices must be sequential for pill stacking");
            held.push(g);
        }
        assert!(r.claim().is_none(), "the cap must refuse one past the limit");
        assert_eq!(r.in_flight(), crate::settings::MAX_CONCURRENT);

        // Dropping a guard must free its slot — v1 leaked these and jammed the cap forever.
        held.pop();
        assert_eq!(r.in_flight(), crate::settings::MAX_CONCURRENT - 1);

        // Bind the guard: leaving it as a temporary drops it immediately, which is what
        // made this assertion lie the first time it was written.
        let reclaimed = r.claim().expect("a freed slot must be reusable");
        assert_eq!(r.in_flight(), crate::settings::MAX_CONCURRENT);

        drop(held);
        assert_eq!(r.in_flight(), 1, "only the reclaimed slot should remain");
        drop(reclaimed);
        assert_eq!(r.in_flight(), 0, "every slot must be released");
    }

    #[test]
    fn slots_are_released_even_on_panic_unwind() {
        let r = Runner::default();
        let r2 = r.clone();
        let _ = std::panic::catch_unwind(move || {
            let _g = r2.claim().unwrap();
            panic!("boom");
        });
        assert_eq!(r.in_flight(), 0, "a panicking run must not leak its slot");
    }

    #[test]
    fn outcomes_map_to_pill_states() {
        // Every failure path must be non-destructive and say so.
        for (o, want_status) in [
            (Outcome::Fixed { text: "x".into() }, "ok"),
            (Outcome::SelectionMoved, "warn"),
            (Outcome::TargetGone, "warn"),
            (Outcome::NothingSelected, "warn"),
            (Outcome::Busy, "warn"),
            (Outcome::TooLong { chars: 9000, max: 5000 }, "warn"),
            (Outcome::Failed { reason: "nope".into() }, "fail"),
        ] {
            let (status, head, _hint) = o.display();
            assert_eq!(status, want_status, "{o:?}");
            assert!(!head.is_empty(), "{o:?} needs a headline");
        }
        // The two clipboard-fallback outcomes must both tell the user how to recover.
        for o in [Outcome::SelectionMoved, Outcome::TargetGone] {
            let (_, _, hint) = o.display();
            assert!(hint.contains("+V"), "{o:?} must point at the clipboard fallback");
        }
    }

    #[test]
    fn sentinel_is_not_empty() {
        // An empty sentinel reintroduces the clipboard-ownership bug from phase 0.
        assert!(!SENTINEL.is_empty());
    }

    // ------------------------------------------------------------------ fakes

    /// A tiny simulated desktop: one text selection, one clipboard, a log of every paste, and a
    /// model whose answers the test releases one by one.
    #[derive(Default)]
    struct World {
        selection: String,
        clipboard: String,
        /// (what was selected at the moment, what was pasted)
        pastes: Vec<(String, String)>,
        notes: Vec<(String, PillNote)>,
        /// (window, headline) in the order verdicts were shown
        finals: Vec<(String, String)>,
        entered: Vec<String>,
        released: HashSet<String>,
        /// Inputs the fake model answers with an unusable (empty) text.
        unusable: HashSet<String>,
    }

    #[derive(Default)]
    struct FakeEnv {
        w: Mutex<World>,
        cv: Condvar,
    }

    const FAIL_AFTER: Duration = Duration::from_secs(5);

    impl FakeEnv {
        fn select(&self, t: &str) {
            self.w.lock().unwrap().selection = t.to_string();
        }
        fn wait_for(&self, what: &str, f: impl Fn(&World) -> bool) {
            let deadline = std::time::Instant::now() + FAIL_AFTER;
            loop {
                if f(&self.w.lock().unwrap()) {
                    return;
                }
                assert!(std::time::Instant::now() < deadline, "timed out waiting for {what}");
                thread::sleep(Duration::from_millis(2));
            }
        }
        /// The model has been asked to fix `n` selections.
        fn wait_asked(&self, n: usize) {
            self.wait_for("the model call", |w| w.entered.len() >= n);
        }
        fn release(&self, text: &str) {
            self.w.lock().unwrap().released.insert(text.to_string());
            self.cv.notify_all();
        }
        fn pastes(&self) -> Vec<(String, String)> {
            self.w.lock().unwrap().pastes.clone()
        }
    }

    impl Env for FakeEnv {
        fn clip_read(&self) -> String {
            self.w.lock().unwrap().clipboard.clone()
        }
        fn clip_write(&self, text: &str) {
            self.w.lock().unwrap().clipboard = text.to_string();
        }
        fn send(&self, combo: Combo) -> Result<(), String> {
            let mut w = self.w.lock().unwrap();
            match combo {
                // Like macOS: copying with nothing selected leaves the clipboard unchanged.
                Combo::Copy => {
                    if !w.selection.is_empty() {
                        w.clipboard = w.selection.clone();
                    }
                }
                // Pasting replaces the selection and leaves a caret.
                Combo::Paste => {
                    let rec = (w.selection.clone(), w.clipboard.clone());
                    w.pastes.push(rec);
                    w.selection.clear();
                }
            }
            Ok(())
        }
        fn active_window(&self) -> Option<String> {
            Some("com.test.Notes".into())
        }
        fn focus_window(&self, _id: &str) -> Result<(), String> {
            Ok(())
        }
        fn app_id(&self) -> String {
            "dev.test.fixgrammar".into()
        }
        fn correct(&self, _kind: ProviderKind, req: &Request<'_>) -> Result<String, ProviderError> {
            let mut w = self.w.lock().unwrap();
            w.entered.push(req.text.to_string());
            self.cv.notify_all();
            let deadline = std::time::Instant::now() + FAIL_AFTER;
            while !w.released.contains(req.text) {
                let left = deadline.saturating_duration_since(std::time::Instant::now());
                assert!(!left.is_zero(), "model call for {:?} was never released", req.text);
                w = self.cv.wait_timeout(w, left).unwrap().0;
            }
            if w.unusable.contains(req.text) {
                return Ok(String::new());
            }
            Ok(req.text.to_uppercase())
        }
        fn pill_open(&self, slot: usize) -> Option<String> {
            Some(format!("pill-{slot}"))
        }
        fn pill_note(&self, window: &str, state: PillNote) {
            self.w.lock().unwrap().notes.push((window.to_string(), state));
        }
        fn pill_finish(&self, window: &str, _status: &str, head: &str, _hint: &str) {
            self.w.lock().unwrap().finals.push((window.to_string(), head.to_string()));
        }
        fn sleep(&self, _d: Duration) {}
    }

    /// The invariant that matters most: whatever was pasted is the fix of exactly the text that
    /// was selected when the paste happened.
    fn assert_never_wrong_text(env: &FakeEnv) {
        for (selected, pasted) in env.pastes() {
            assert_eq!(pasted, selected.to_uppercase(), "pasted text does not belong to the selection it replaced");
        }
    }

    fn start<'s, 'e: 's>(
        scope: &'s thread::Scope<'s, 'e>,
        runner: &'e Runner,
        env: &'e FakeEnv,
    ) -> thread::ScopedJoinHandle<'s, Outcome> {
        scope.spawn(move || runner.run_with(env, &Settings::default(), &|| None))
    }

    // ------------------------------------------------------------------ ordering tests

    #[test]
    fn a_single_fix_is_placed_and_the_original_is_left_on_the_clipboard() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        env.select("alpha");
        env.release("alpha");
        let out = runner.run_with(&env, &Settings::default(), &|| None);
        assert_eq!(out, Outcome::Fixed { text: "ALPHA".into() });
        assert_eq!(env.pastes(), vec![("alpha".to_string(), "ALPHA".to_string())]);
        assert_eq!(env.clip_read(), "alpha", "Cmd+V must undo the fix");
        assert!(runner.unplaced().is_empty());
    }

    #[test]
    fn two_overlapping_runs_the_later_waits_and_the_earlier_cannot_be_placed() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        thread::scope(|s| {
            env.select("alpha");
            let a = start(s, &runner, &env);
            env.wait_asked(1);

            // The user selects something else while the first call is still in flight.
            env.select("bravo");
            let b = start(s, &runner, &env);
            env.wait_asked(2);

            // The later answer arrives first. It must wait for the earlier fix, and say so.
            env.release("bravo");
            env.wait_for("the waiting pill", |w| w.notes.contains(&("pill-1".to_string(), PillNote::Waiting)));
            assert!(env.pastes().is_empty(), "the later fix pasted before the earlier one had its turn");

            env.release("alpha");
            assert_eq!(a.join().unwrap(), Outcome::SelectionMoved);
            assert_eq!(b.join().unwrap(), Outcome::Fixed { text: "BRAVO".into() });
        });
        assert_eq!(env.pastes(), vec![("bravo".to_string(), "BRAVO".to_string())]);
        // B placed fine afterwards, so the list is cleared; A's text stays on the clipboard.
        assert!(runner.unplaced().is_empty());
        assert_eq!(env.clip_read(), "ALPHA", "the earlier fix is not lost");
        let w = env.w.lock().unwrap();
        let order: Vec<_> = w.finals.iter().map(|(win, _)| win.as_str()).collect();
        assert_eq!(order, ["pill-0", "pill-1"], "verdicts must come in capture order");
        assert!(w.notes.contains(&("pill-1".to_string(), PillNote::Placing)));
    }

    #[test]
    fn a_fix_finished_before_the_next_starts_is_placed_normally() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        for t in ["alpha", "bravo"] {
            env.select(t);
            env.release(t);
            assert_eq!(
                runner.run_with(&env, &Settings::default(), &|| None),
                Outcome::Fixed { text: t.to_uppercase() }
            );
        }
        assert_eq!(env.pastes().len(), 2);
        assert!(runner.unplaced().is_empty());
        assert_never_wrong_text(&env);
    }

    #[test]
    fn a_collapsed_selection_is_never_pasted_over() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        thread::scope(|s| {
            env.select("alpha");
            let a = start(s, &runner, &env);
            env.wait_asked(1);
            env.select(""); // the user clicked elsewhere
            env.release("alpha");
            assert_eq!(a.join().unwrap(), Outcome::SelectionMoved);
        });
        assert!(env.pastes().is_empty());
        assert_eq!(env.clip_read(), "ALPHA", "the fix is on the clipboard for a manual paste");
        assert_eq!(runner.unplaced(), vec!["ALPHA".to_string()]);
    }

    #[test]
    fn wrong_text_is_never_pasted_in_any_ordering() {
        // Two overlapping runs; the user's selection is left on either one; answers arrive in
        // either order. Whatever happens, a paste may only replace the text it was made for.
        for answer_order in [["alpha", "bravo"], ["bravo", "alpha"]] {
            for final_selection in ["alpha", "bravo", ""] {
                let (runner, env) = (Runner::default(), FakeEnv::default());
                thread::scope(|s| {
                    env.select("alpha");
                    let a = start(s, &runner, &env);
                    env.wait_asked(1);
                    env.select("bravo");
                    let b = start(s, &runner, &env);
                    env.wait_asked(2);
                    env.select(final_selection);

                    env.release(answer_order[0]);
                    thread::sleep(Duration::from_millis(20));
                    env.release(answer_order[1]);
                    let (oa, ob) = (a.join().unwrap(), b.join().unwrap());
                    for o in [oa, ob] {
                        assert!(matches!(o, Outcome::Fixed { .. } | Outcome::SelectionMoved), "{o:?}");
                    }
                });
                assert_never_wrong_text(&env);
                // Only one text can be selected at the end, so at most one paste happened.
                assert!(env.pastes().len() <= 1, "{answer_order:?} {final_selection:?}");
                let w = env.w.lock().unwrap();
                assert_eq!(w.finals.len(), 2, "every run must settle its pill");
                let order: Vec<_> = w.finals.iter().map(|(win, _)| win.as_str()).collect();
                assert_eq!(order, ["pill-0", "pill-1"], "verdicts out of order for {answer_order:?}");
            }
        }
    }

    #[test]
    fn an_early_failure_does_not_block_later_fixes() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        // Nothing selected: ends before the model is asked, but had a ticket.
        assert_eq!(runner.run_with(&env, &Settings::default(), &|| None), Outcome::NothingSelected);
        env.select("alpha");
        env.release("alpha");
        assert_eq!(runner.run_with(&env, &Settings::default(), &|| None), Outcome::Fixed { text: "ALPHA".into() });
    }

    #[test]
    fn turns_skip_tickets_that_ended_early() {
        let turns = Arc::new(Turns::default());
        let (t0, t1, t2) = (turns.take(), turns.take(), turns.take());
        drop(t1); // finished out of order, before its turn
        let long = Duration::from_secs(5);
        assert_eq!(t0.wait_turn(long, || panic!("first in line must not wait")), Ok(false));
        drop(t0);
        assert_eq!(t2.wait_turn(long, || panic!("an ended ticket must not hold up the next")), Ok(false));
    }

    #[test]
    fn the_unplaced_list_is_bounded_and_keeps_the_newest() {
        let r = Runner::default();
        for i in 0..UNPLACED_MAX + 3 {
            r.keep_unplaced(&format!("fix {i}"));
        }
        let kept = r.unplaced();
        assert_eq!(kept.len(), UNPLACED_MAX);
        assert_eq!(kept.last().unwrap(), &format!("fix {}", UNPLACED_MAX + 2));
    }

    #[test]
    fn waiting_for_a_turn_has_a_limit_and_a_gave_up_ticket_frees_the_queue() {
        let turns = Arc::new(Turns::default());
        let (t0, t1, t2) = (turns.take(), turns.take(), turns.take());
        // t0 is stuck. t1 gives up after its limit...
        assert_eq!(t1.wait_turn(Duration::from_millis(30), || {}), Err(()));
        drop(t1);
        // ...and does not hold up t2 once t0 is done.
        drop(t0);
        assert_eq!(t2.wait_turn(Duration::from_secs(5), || panic!("must be next")), Ok(false));
    }

    #[test]
    fn a_stuck_earlier_run_fails_the_later_one_cleanly() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        let settings = Settings { timeout_secs: 0, ..Settings::default() };
        let _stuck = runner.turns.take(); // an earlier run that never finishes
        env.select("alpha");
        env.release("alpha");
        let out = runner.run_with(&env, &settings, &|| None);
        // Limit is timeout (0) + margin: it gives up with a clear failure and never pastes.
        assert!(matches!(out, Outcome::Failed { .. }), "{out:?}");
        assert!(env.pastes().is_empty());
        assert_eq!(env.w.lock().unwrap().finals.len(), 1, "the pill must be settled");
    }

    #[test]
    fn pill_slots_use_the_lowest_free_one() {
        let r = Runner::default();
        let (a, b, c) = (r.claim().unwrap(), r.claim().unwrap(), r.claim().unwrap());
        assert_eq!((a.index, b.index, c.index), (0, 1, 2));
        drop(a); // the first run finishes before the others
        let d = r.claim().unwrap();
        assert_eq!(d.index, 0, "slot 0 is free; 1 and 2 still have pills showing");
        let e = r.claim().unwrap();
        assert_eq!(e.index, 3);
        assert!(![b.index, c.index, e.index].contains(&d.index));
    }

    #[test]
    fn an_unplaced_fix_survives_a_later_runs_clipboard_restore() {
        // The two-overlap sequence: A cannot be placed, B (captured earlier) is placed after.
        let (runner, env) = (Runner::default(), FakeEnv::default());
        env.clip_write("user's own clipboard");
        thread::scope(|s| {
            env.select("alpha");
            let a = start(s, &runner, &env);
            env.wait_asked(1);
            env.select("bravo");
            let b = start(s, &runner, &env);
            env.wait_asked(2);
            env.release("bravo");
            env.wait_for("the waiting pill", |w| w.notes.contains(&("pill-1".to_string(), PillNote::Waiting)));
            env.release("alpha");
            assert_eq!(a.join().unwrap(), Outcome::SelectionMoved);
            assert_eq!(b.join().unwrap(), Outcome::Fixed { text: "BRAVO".into() });
        });
        assert_eq!(env.clip_read(), "ALPHA", "A's pill said Cmd+V pastes its fix; B must not overwrite it");
        // A run that captures while a fix is unplaced also hands the clipboard back intact.
        let (runner, env) = (Runner::default(), FakeEnv::default());
        runner.keep_unplaced("EARLIER FIX");
        env.select("charlie");
        env.release("charlie");
        assert_eq!(runner.run_with(&env, &Settings::default(), &|| None), Outcome::Fixed { text: "CHARLIE".into() });
        assert_eq!(env.clip_read(), "EARLIER FIX");
    }

    #[test]
    fn unplaced_fixes_expire_and_a_success_clears_the_list() {
        let r = Runner::default();
        let t0 = Instant::now();
        r.keep_unplaced_at("old", t0);
        assert_eq!(r.keep_unplaced_at("new", t0 + UNPLACED_TTL - Duration::from_secs(1)), 2);
        assert_eq!(r.unplaced_at(t0 + UNPLACED_TTL + Duration::from_secs(1)), vec!["new".to_string()]);
        assert!(r.unplaced_at(t0 + 2 * UNPLACED_TTL).is_empty());

        let (runner, env) = (Runner::default(), FakeEnv::default());
        runner.keep_unplaced("stale");
        env.select("delta");
        env.release("delta");
        runner.run_with(&env, &Settings::default(), &|| None);
        assert!(runner.unplaced().is_empty(), "a successful paste clears the list");
    }

    #[test]
    fn an_unusable_response_is_never_pasted() {
        let (runner, env) = (Runner::default(), FakeEnv::default());
        env.w.lock().unwrap().unusable.insert("alpha".into());
        env.select("alpha");
        env.release("alpha");
        let out = runner.run_with(&env, &Settings::default(), &|| None);
        assert_eq!(out, Outcome::Failed { reason: "unusable response".into() });
        assert!(env.pastes().is_empty());
    }
}
