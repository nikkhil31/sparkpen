// The status pill's behaviour.
//
// State arrives in the URL, not through an event. The event route was tried first and
// abandoned: even with the capability granted and a readiness handshake in place, `listen`
// in this overlay never received what Rust emitted — proven by having the page rename its own
// window on receipt and watching the title never change. Reading `location.search` on load
// has nothing to synchronise, so there is no ordering left to get wrong.
//
// Two behaviours carried over from v1's pill, both learned the hard way:
//   * the label advances on REAL elapsed time, never a fake percentage — a bar that stalls at
//     90% costs more trust than a spinner
//   * a verdict is held long enough to read before fading, and problems are held longer

import { invoke } from "@tauri-apps/api/core";
import { getCurrentWindow } from "@tauri-apps/api/window";

// Errors here go to Rust (scrubbed there; sent only if the user opted in). Best effort.
function report(kind: string, name: string, stack = "") {
  void invoke("report_frontend_error", { kind, name, stack }).catch(() => {});
}
window.addEventListener("error", (e) => report("pill", e.error?.name ?? "Error", e.error?.stack ?? ""));
window.addEventListener("unhandledrejection", (e) => report("pill", e.reason?.name ?? "Error", e.reason?.stack ?? ""));

type Status = "ok" | "warn" | "fail";

const STAGES: [number, string][] = [
  [0, "reading your text…"],
  [1300, "fixing grammar…"],
  [4000, "almost done…"],
];
const HOLD_MS: Record<Status, number> = { ok: 1100, warn: 3200, fail: 3200 };
const GLYPHS: Record<Status, string> = { ok: "✓", warn: "!", fail: "×" };

const pill = document.getElementById("pill")!;
const glyph = document.getElementById("glyph")!;
const label = document.getElementById("label")!;
const hint = document.getElementById("hint")!;

function close() {
  pill.classList.add("leaving");
  // Let the fade finish before the window disappears, or it vanishes mid-animation.
  // Hide, never close: Rust reuses this window (creating one per fix activated the app).
  window.setTimeout(() => void getCurrentWindow().hide(), 200);
}

function showVerdict(status: Status, head: string, sub: string) {
  pill.classList.add(status);
  glyph.textContent = GLYPHS[status] ?? "•";
  label.textContent = head;
  hint.textContent = sub;
  window.setTimeout(close, HOLD_MS[status] ?? 1200);
}

// Queued behind an earlier fix. No stage animation: nothing is happening for this one yet. The
// backstop is long because the wait can span the earlier fix's whole model call.
function runWaitingState() {
  label.textContent = "waiting for earlier fix…";
  hint.textContent = "fixes are placed in order";
  window.setTimeout(close, 120_000);
}

function runWorkingState(offsetMs = 0) {
  const started = Date.now() - offsetMs;
  const ticker = window.setInterval(() => {
    const elapsed = Date.now() - started;
    const stage = STAGES.filter(([at]) => elapsed >= at).pop();
    if (stage && label.textContent !== stage[1]) label.textContent = stage[1];
  }, 200);

  // Backstop: if Rust dies without navigating us to a verdict, leave rather than sit here
  // implying work is still happening. The model call is bounded by the app's own timeout, so
  // anything past this has lost its verdict.
  window.setTimeout(() => {
    window.clearInterval(ticker);
    close();
  }, 45_000);
}

const params = new URLSearchParams(window.location.search);
// Test hook (SPARKPEN_TEST_CRASH=frontend opens the pill with this): proves the pill reports errors.
if (params.has("test_throw"))
  window.setTimeout(() => {
    throw new Error("SPARKPEN_TEST_CRASH pill");
  }, 100);
const status = params.get("status") as Status | null;

if (params.has("idle")) {
  // Parked while hidden, waiting to be reused: no timers, nothing to show.
} else if (status && status in HOLD_MS) {
  showVerdict(status, params.get("label") ?? status, params.get("hint") ?? "");
} else if (params.has("waiting")) {
  runWaitingState();
} else {
  runWorkingState(Number(params.get("at")) || 0);
}
