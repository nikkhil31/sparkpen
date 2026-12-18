// Typed wrappers over the Rust commands. In a plain browser (`npm run dev`, no Tauri) a small
// in-memory mock answers instead, so every UI state can be developed and screenshotted without
// the app. `?mock=nokey|attention|fail|error|timeout|crashprompt` forces a state.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { friendlyUpdateError, isNoPlatformError } from "./updateErrors";
import type { ManualUpdate } from "./manualUpdate";

export type Provider = "anthropic" | "openai" | "gemini" | "open-router";
export const PROVIDER_IDS = ["anthropic", "openai", "gemini", "open-router"] as const satisfies readonly Provider[];
export type Tone = "keep" | "casual" | "formal" | "friendly";
export type Length = "keep" | "concise";
export type Spelling = "auto" | "us" | "uk";

export interface Style {
  tone: Tone;
  length: Length;
  spelling: Spelling;
}

export interface Settings {
  provider: Provider;
  openai_model: string;
  gemini_model: string;
  openrouter_model: string;
  anthropic_model: string;
  hotkey: string;
  pill_style: string;
  timeout_secs: number;
  max_chars: number;
  prompt_extra: string;
  style: Style;
  onboarded: boolean;
  onboarding_step: string;
  onboarding_done: boolean;
}

export interface DiagField {
  key: string;
  label: string;
  value: string;
}

export interface AccessibilityStatus {
  accessibility: "ok" | "missing" | "not-applicable";
  needs_restart: boolean;
  /** The app macOS lists in Privacy & Security → Accessibility for this run. */
  launcher: string | null;
  /** Running from inside an .app bundle (a real install), under any name. */
  packaged: boolean;
}

export interface Onboarding {
  step: string;
  done: boolean;
}

export interface LastFix {
  status: "ok" | "warn" | "fail";
  head: string;
  hint: string;
  at_ms: number;
  elapsed_ms: number;
  chars: number;
}

export interface ProviderCheck {
  provider: Provider;
  ready: boolean;
  detail: string;
}

export interface AppStatus {
  hotkey: string;
  hotkey_registered: boolean;
  provider: Provider;
  model: string;
  provider_checks: ProviderCheck[];
  accessibility: "ok" | "missing" | "not-applicable";
  needs_restart: boolean;
  input_error: string | null;
  /** Linux Wayland session: Sparkpen needs X11 and cannot work here. */
  wayland: boolean;
  /** False when the tray / menu-bar icon could not be created. */
  tray_ok: boolean;
  last_fix: LastFix | null;
  style_preview: string;
  notice: string | null;
  onboarded: boolean;
}

export interface Preview {
  fixed: string;
  elapsed_ms: number;
  provider: Provider;
  model: string;
  style_applied: string;
}

export interface VerifyResult {
  elapsed_ms: number;
  sample: string;
}
export interface VerifyFailure {
  message: string;
  /** A 401/403: the key itself is wrong, so "Save anyway" would be a mistake. */
  rejected: boolean;
}

export interface Chrome {
  platform: "macos" | "windows" | "linux";
  overlay_titlebar: boolean;
  vibrancy: boolean;
}

const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
const mockMode = typeof location !== "undefined" ? new URLSearchParams(location.search).get("mock") : null;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));

// ------------------------------------------------------------------ browser mock

let mockSettings: Settings = {
  provider: "anthropic",
  openai_model: "gpt-4.1-mini",
  gemini_model: "gemini-3.5-flash-lite",
  openrouter_model: "anthropic/claude-haiku-4.5",
  anthropic_model: "claude-haiku-4-5-20251001",
  hotkey: "ctrl+alt+shift+g",
  pill_style: "sparkle",
  timeout_secs: 30,
  max_chars: 5000,
  prompt_extra: "",
  style: { tone: "keep", length: "keep", spelling: "auto" },
  onboarded: true,
  onboarding_step: "",
  onboarding_done: !(mockMode === "onboarding" || mockMode === "packaged"),
};
let mockCrashReport: string | null =
  mockMode === "crashprompt"
    ? JSON.stringify({
        kind: "crash",
        app_version: "0.3.0",
        message: "byte index",
        location: "src/flow.rs:10",
        frames: ["sparkpen_lib::flow::run at src/flow.rs:10", "std"],
      })
    : null;
// `?mock=onboarding` replays the welcome flow: the permission starts off and is "granted" (with
// a restart pending) after the System Settings button is pressed.
// `?mock=packaged` is the same flow as a packaged install (no developer-only notes).
const mockFlow = mockMode === "onboarding" || mockMode === "packaged";
let mockOnboarding: Onboarding = { step: mockFlow ? "welcome" : "", done: !mockFlow };
let mockAccess: AccessibilityStatus["accessibility"] = mockFlow || mockMode === "attention" ? "missing" : "ok";
let mockRestarted = false;
let mockAutostart = false;
const mockKeys = new Set<string>(mockFlow || mockMode === "nokey" ? [] : ["anthropic"]);
let mockNotice: string | null = null;

const STYLE_WORDS = {
  casual: "Make the tone a little more casual and relaxed.",
  formal: "Make the tone more formal and professional.",
  friendly: "Make the tone warmer and friendlier.",
  concise: "Tighten wordy phrasing; remove filler without losing meaning.",
  us: "Use American English spelling.",
  uk: "Use British English spelling.",
};
function mockStyleText(s: Settings) {
  const p: string[] = [];
  if (s.style.tone !== "keep") p.push(STYLE_WORDS[s.style.tone]);
  if (s.style.length === "concise") p.push(STYLE_WORDS.concise);
  if (s.style.spelling !== "auto") p.push(STYLE_WORDS[s.style.spelling]);
  if (s.prompt_extra.trim()) p.push(s.prompt_extra.trim());
  return p.join(" ");
}

function mockFix(text: string) {
  const map: [RegExp, string][] = [
    [/\btheir going\b/gi, "They're going"],
    [/\blibary\b/gi, "library"],
    [/\btomorow\b/gi, "tomorrow"],
    [/\bme and him\b/gi, "he and I"],
    [/\bsentence have\b/gi, "sentence has"],
    [/\bteh\b/gi, "the"],
    [/\bdont\b/gi, "don't"],
    [/\brecieve\b/gi, "receive"],
  ];
  let out = text;
  for (const [re, to] of map) out = out.replace(re, to);
  return out;
}

function selectedModel(s: Settings): string {
  switch (s.provider) {
    case "anthropic":
      return s.anthropic_model;
    case "openai":
      return s.openai_model;
    case "gemini":
      return s.gemini_model;
    case "open-router":
      return s.openrouter_model;
  }
}

async function mock<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  await sleep(120);
  switch (cmd) {
    case "get_settings":
      return mockSettings as T;
    case "pause_hotkey":
    case "resume_hotkey":
      return undefined as T;
    case "save_settings":
      mockSettings = args.settings as Settings;
      return mockSettings as T;
    case "has_api_key":
      return mockKeys.has(args.provider as string) as T;
    case "set_api_key": {
      const k = (args.key as string).trim();
      if (k) mockKeys.add(args.provider as string);
      else mockKeys.delete(args.provider as string);
      return undefined as T;
    }
    case "verify_api_key": {
      await sleep(900);
      const key = args.key as string;
      if (key.startsWith("bad"))
        throw { message: "Anthropic rejected the key", rejected: true } satisfies VerifyFailure;
      if (key.startsWith("net"))
        throw { message: "could not reach the provider", rejected: false } satisfies VerifyFailure;
      return { elapsed_ms: 900, sample: "This sentence has a mistake." } satisfies VerifyResult as T;
    }
    case "crash_report":
      return mockCrashReport as T;
    case "dismiss_crash_report":
      mockCrashReport = null;
      return undefined as T;
    case "diagnostics_preview":
      return [
        { key: "app_version", label: "App version", value: "0.3.0" },
        { key: "os", label: "System", value: "macos 15.1" },
        { key: "arch", label: "Architecture", value: "aarch64" },
        { key: "provider_kind", label: "Provider", value: mockSettings.provider },
        { key: "last_result", label: "Last fix", value: "ok, 40s ago" },
        { key: "uptime_s", label: "Running for", value: "812s" },
      ] satisfies DiagField[] as T;
    case "report_frontend_error":
      return undefined as T;
    case "get_autostart":
      return mockAutostart as T;
    case "set_autostart":
      mockAutostart = args.enabled as boolean;
      return undefined as T;
    case "open_accessibility_settings":
      if (mockFlow) setTimeout(() => (mockAccess = "ok"), 2500);
      return undefined as T;
    case "accessibility_status":
      return {
        accessibility: mockAccess,
        needs_restart: mockFlow && mockAccess === "ok" && !mockRestarted,
        launcher: mockMode === "packaged" ? "Sparkpen" : "Terminal",
        packaged: mockMode === "packaged",
      } satisfies AccessibilityStatus as T;
    case "get_onboarding":
      return { ...mockOnboarding } as T;
    case "set_onboarding":
      mockOnboarding = { step: args.step as string, done: args.done as boolean };
      return undefined as T;
    case "reset_onboarding":
      mockOnboarding = { step: "welcome", done: false };
      return undefined as T;
    case "restart_app":
      mockRestarted = true;
      return undefined as T;
    case "dismiss_notice":
      mockNotice = null;
      return undefined as T;
    case "window_chrome":
      return { platform: "macos", overlay_titlebar: true, vibrancy: false } satisfies Chrome as T;
    case "app_status": {
      const bad = mockMode === "attention" || mockMode === "notray-attention";
      const s = mockSettings;
      return {
        hotkey: s.hotkey,
        hotkey_registered: true,
        provider: s.provider,
        model: selectedModel(s),
        provider_checks: PROVIDER_IDS.map((p) => ({
          provider: p,
          ready: mockKeys.has(p),
          detail: mockKeys.has(p) ? "key saved" : "no key",
        })),
        accessibility: bad ? "missing" : "ok",
        needs_restart: false,
        input_error:
          mockMode === "wayland"
            ? "This desktop uses Wayland, which does not let Sparkpen copy and paste for you in most apps. Sparkpen needs an X11 session."
            : null,
        wayland: mockMode === "wayland",
        tray_ok: mockMode !== "notray" && mockMode !== "notray-attention",
        last_fix:
          mockMode === "fail"
            ? {
                status: "fail",
                head: "OpenAI rejected the key",
                hint: "your text is untouched",
                at_ms: Date.now() - 90_000,
                elapsed_ms: 400,
                chars: 0,
              }
            : {
                status: "ok",
                head: "fixed",
                hint: "Ctrl+V to undo",
                at_ms: Date.now() - 120_000,
                elapsed_ms: 1800,
                chars: 64,
              },
        style_preview: mockStyleText(s),
        notice:
          mockNotice ??
          (mockMode === "notice"
            ? "Sparkpen's own service and sign-in were removed. Add your own API key to keep fixing text."
            : null),
        onboarded: true,
      } satisfies AppStatus as T;
    }
    case "preview_fix": {
      const s = args.settings as Settings;
      await sleep(1500);
      if (mockMode === "error") throw new Error("OpenAI rejected the key");
      if (mockMode === "timeout") throw new Error("timed out after 30s");
      if (!mockKeys.has(s.provider)) throw new Error("no API key set — add one in Settings");
      return {
        fixed: mockFix(args.text as string),
        elapsed_ms: 1500,
        provider: s.provider,
        model: selectedModel(s),
        style_applied: mockStyleText(s),
      } satisfies Preview as T;
    }
    default:
      throw new Error(`mock: unknown command ${cmd}`);
  }
}

function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  return inTauri ? invoke<T>(cmd, args) : mock<T>(cmd, args);
}

/** Subscribe to a Rust event. A no-op in a plain browser. */
export async function onEvent<T>(name: string, cb: (payload: T) => void): Promise<() => void> {
  if (!inTauri) return () => {};
  return listen<T>(name, (e) => cb(e.payload));
}

/** Links the app opens: web pages over https, and the Report a problem mail draft. Nothing else. */
export function isOpenableLink(url: string): boolean {
  try {
    const { protocol } = new URL(url);
    return protocol === "https:" || protocol === "mailto:";
  } catch {
    return false;
  }
}

export async function openLink(url: string) {
  if (!isOpenableLink(url)) throw new Error("This link can't be opened from the app.");
  if (inTauri) {
    const { openUrl } = await import("@tauri-apps/plugin-opener");
    await openUrl(url);
  } else window.open(url, "_blank", "noopener");
}

export interface UpdateInfo {
  version: string;
  notes: string | null;
}

/** The update server has nothing for this machine (Linux deb, dev build). Not a failure. */
export class UpdateUnavailable extends Error {
  /** The manifest has no entry for this OS (Linux): a manual check can still say if one exists. */
  constructor(
    message: string,
    readonly noPlatform = false,
  ) {
    super(message);
  }
}

/** Ask the public release list whether a newer version exists (no install). */
export async function checkManualUpdate(): Promise<ManualUpdate> {
  if (!inTauri) {
    await new Promise((r) => setTimeout(r, 400));
    const newer = mockMode === "linuxupdate";
    return {
      latest: newer ? "9.9.9" : "0.2.3",
      current: "0.2.3",
      newer,
    };
  }
  return invoke<ManualUpdate>("check_manual_update");
}

type DownloadEvent =
  | { event: "Started"; data: { contentLength?: number } }
  | { event: "Progress"; data: { chunkLength: number } }
  | { event: "Finished" };

// Held between "check" and "install" so the install downloads exactly what was offered.
let pendingUpdate: { downloadAndInstall: (onEvent?: (e: DownloadEvent) => void) => Promise<void> } | null = null;

/** Ask the update server for a newer release. Resolves null when already up to date. */
export async function checkForUpdate(): Promise<UpdateInfo | null> {
  if (!inTauri) {
    // Browser mock: `?mock=update` offers a release, anything else is up to date.
    await new Promise((r) => setTimeout(r, 600));
    // Linux has no update entry: `?mock=linuxupdate` / `?mock=linuxuptodate` take the manual path.
    if (mockMode === "linuxupdate" || mockMode === "linuxuptodate") {
      throw new UpdateUnavailable(friendlyUpdateError("no fallback platforms") ?? "", true);
    }
    if (mockMode === "update") {
      pendingUpdate = {
        downloadAndInstall: async (onEvent) => {
          onEvent?.({ event: "Started", data: { contentLength: 100 } });
          for (let i = 0; i < 10; i++) {
            await new Promise((r) => setTimeout(r, 150));
            onEvent?.({ event: "Progress", data: { chunkLength: 10 } });
          }
          onEvent?.({ event: "Finished" });
        },
      };
      return { version: "9.9.9", notes: "Mock release notes." };
    }
    return null;
  }
  // `tauri dev` would offer to replace the dev binary with a release build.
  if (import.meta.env.DEV) throw new UpdateUnavailable("Updates are turned off in development builds.");
  const { check } = await import("@tauri-apps/plugin-updater");
  let update;
  try {
    update = await check();
  } catch (e) {
    const friendly = friendlyUpdateError(e);
    if (friendly) throw new UpdateUnavailable(friendly, isNoPlatformError(e));
    throw e;
  }
  if (!update) return null;
  pendingUpdate = update;
  return { version: update.version, notes: update.body ?? null };
}

/** Download and install the update found by `checkForUpdate`. `onProgress` gets 0-100. */
export async function installUpdate(onProgress?: (percent: number | null) => void): Promise<void> {
  if (!pendingUpdate) throw new Error("No update to install. Check for updates first.");
  let total = 0;
  let done = 0;
  await pendingUpdate.downloadAndInstall((e) => {
    if (e.event === "Started") total = e.data.contentLength ?? 0;
    else if (e.event === "Progress") {
      done += e.data.chunkLength;
      onProgress?.(total > 0 ? Math.min(100, Math.round((done / total) * 100)) : null);
    }
  });
}

export async function setWindowTitle(title: string) {
  document.title = title;
  if (!inTauri) return;
  try {
    const { getCurrentWindow } = await import("@tauri-apps/api/window");
    await getCurrentWindow().setTitle(title);
  } catch {
    /* the title is cosmetic */
  }
}

function asVerifyFailure(e: unknown): VerifyFailure {
  if (e && typeof e === "object" && "message" in e) return e as VerifyFailure;
  return { message: String(e), rejected: false };
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  // Rust clamps and re-registers the hotkey, then returns what it actually stored.
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  /** While the hotkey recorder listens, the global hotkey is released so its own combo can be recorded. */
  pauseHotkey: () => call<void>("pause_hotkey"),
  resumeHotkey: () => call<void>("resume_hotkey"),
  // Only whether a key exists is ever returned — never its value.
  hasApiKey: (provider: Provider) => call<boolean>("has_api_key", { provider }),
  /** An empty key removes it. */
  setApiKey: (provider: Provider, key: string) => call<void>("set_api_key", { provider, key }),
  verifyApiKey: (provider: Provider, key: string, model: string) =>
    call<VerifyResult>("verify_api_key", { provider, key, model }).catch((e) => {
      throw asVerifyFailure(e);
    }),
  getAutostart: () => call<boolean>("get_autostart"),
  setAutostart: (enabled: boolean) => call<void>("set_autostart", { enabled }),
  appStatus: () => call<AppStatus>("app_status"),
  openAccessibilitySettings: () => call<void>("open_accessibility_settings"),
  accessibilityStatus: () => call<AccessibilityStatus>("accessibility_status"),
  getOnboarding: () => call<Onboarding>("get_onboarding"),
  setOnboarding: (step: string, done: boolean) => call<void>("set_onboarding", { step, done }),
  resetOnboarding: () => call<void>("reset_onboarding"),
  restartApp: () => call<void>("restart_app"),
  dismissNotice: () => call<void>("dismiss_notice"),
  windowChrome: () => call<Chrome>("window_chrome"),
  previewFix: (text: string, settings: Settings) => call<Preview>("preview_fix", { text, settings }),
  // crash and problem reports
  /** The last crash, if one is waiting to be reported. It stays on this computer. */
  crashReport: () => call<string | null>("crash_report"),
  dismissCrashReport: () => call<void>("dismiss_crash_report"),
  diagnosticsPreview: () => call<DiagField[]>("diagnostics_preview"),
  /** Best effort: reporting an error must never raise one. Rust scrubs it. */
  reportFrontendError: (kind: string, name: string, stack: string) =>
    call<void>("report_frontend_error", { kind, name, stack }).catch(() => {}),
};

export function modelField(p: Provider): "openai_model" | "gemini_model" | "openrouter_model" | "anthropic_model" {
  switch (p) {
    case "anthropic":
      return "anthropic_model";
    case "openai":
      return "openai_model";
    case "gemini":
      return "gemini_model";
    case "open-router":
      return "openrouter_model";
  }
}

/** A short human label for the style in effect, e.g. "Formal, UK" or "default". */
export function styleLabel(s: Settings): string {
  const parts: string[] = [];
  if (s.style.tone !== "keep") parts.push(s.style.tone[0].toUpperCase() + s.style.tone.slice(1));
  if (s.style.length === "concise") parts.push("Concise");
  if (s.style.spelling !== "auto") parts.push(s.style.spelling.toUpperCase());
  if (s.prompt_extra.trim()) parts.push("note");
  return parts.length ? parts.join(", ") : "default";
}
