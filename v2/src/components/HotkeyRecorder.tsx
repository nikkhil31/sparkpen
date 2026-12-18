import { useEffect, useRef, useState } from "react";
import { api } from "@/lib/api";
import { Button } from "@/components/ui/button";
import { HotkeyKbd } from "@/components/Kbd";
import { isWindows } from "@/lib/platform";

/**
 * The key's name for the settings file. Letters and digits come from the physical key
 * (`code`), not `key`: with Option held macOS reports `key` as a typed symbol ("©" for Option+G),
 * which the Rust parser cannot read.
 */
export function keyName(e: Pick<KeyboardEvent, "key" | "code">): string {
  const m = /^(?:Key([A-Z])|Digit([0-9]))$/.exec(e.code);
  if (m) return (m[1] ?? m[2]).toLowerCase();
  return e.key.toLowerCase();
}

export type KeyDecision =
  | { kind: "pass" } // let the browser handle it (Tab moves focus)
  | { kind: "cancel" }
  | { kind: "wait" } // modifier-only press: the user is still assembling the combo
  | { kind: "error"; message: string }
  | { kind: "commit"; hotkey: string };

/** What a keypress means while recording. Pure, so the keyboard rules are unit-tested. */
export function decideKey(
  e: Pick<KeyboardEvent, "key" | "code" | "metaKey" | "ctrlKey" | "altKey" | "shiftKey">,
): KeyDecision {
  if (e.key === "Escape") return { kind: "cancel" };
  // Tab without a modifier is navigation, never a combo: let it through (and stop recording)
  // so recording cannot trap keyboard focus.
  if (e.key === "Tab" && !e.metaKey && !e.ctrlKey && !e.altKey) return { kind: "pass" };
  if (["Meta", "Control", "Alt", "Shift"].includes(e.key)) return { kind: "wait" };

  const mods: string[] = [];
  if (e.metaKey) mods.push("super");
  if (e.ctrlKey) mods.push("ctrl");
  if (e.altKey) mods.push("alt");
  if (e.shiftKey) mods.push("shift");

  // A bare key would be grabbed globally and stolen from every application.
  if (mods.length === 0) return { kind: "error", message: "Needs at least one modifier." };
  return { kind: "commit", hotkey: [...mods, keyName(e)].join("+") };
}

/**
 * A caution for a combination that is legal but a poor choice on this platform, or null. Only
 * Windows has any: Ctrl+Alt is how many keyboard layouts type AltGr characters (@, €, {), so a
 * hotkey made of just Ctrl+Alt and a letter can swallow typing, and the Win key is mostly
 * claimed by the shell before an app sees it. Pure, so it is unit-tested.
 */
export function hotkeyAdvice(hotkey: string, platform: "windows" | "other"): string | null {
  if (platform !== "windows") return null;
  const parts = hotkey.toLowerCase().split("+");
  const mods = parts.slice(0, -1);
  if (mods.includes("super")) {
    return "Windows keeps most Win-key shortcuts for itself, so this one may not work. Ctrl+Alt+Shift is safer.";
  }
  if (mods.includes("ctrl") && mods.includes("alt") && !mods.includes("shift")) {
    return "Ctrl+Alt is the same as AltGr on many keyboards, so this can interfere with typing. Add Shift to be safe.";
  }
  return null;
}

/** Record a combo from a real keypress rather than making the user type "super+shift+g". */
export function HotkeyRecorder({
  value,
  onChange,
  error,
  idleLabel,
}: {
  value: string;
  onChange: (h: string) => void;
  error?: string;
  /** Text for the idle button. Default: the current combo itself. */
  idleLabel?: string;
}) {
  const [recording, setRecording] = useState(false);
  const [localError, setLocalError] = useState("");
  const [announce, setAnnounce] = useState("");
  const buttonRef = useRef<HTMLButtonElement>(null);

  // Release the global hotkey while listening (or its own combo would fire a fix instead of being
  // recorded), and always bind it again, however recording ends, including unmounting.
  useEffect(() => {
    if (!recording) return;
    void api.pauseHotkey().catch(() => {});
    return () => void api.resumeHotkey().catch(() => {});
  }, [recording]);

  useEffect(() => {
    if (!recording) return;
    const stop = (refocus: boolean, note: string) => {
      setRecording(false);
      setAnnounce(note);
      if (refocus) buttonRef.current?.focus();
    };
    const onKey = (e: KeyboardEvent) => {
      const d = decideKey(e);
      if (d.kind === "pass") return stop(false, "Recording cancelled.");
      e.preventDefault();
      e.stopPropagation();
      if (d.kind === "cancel") return stop(true, "Recording cancelled.");
      if (d.kind === "wait") return;
      if (d.kind === "error") return setLocalError(d.message);
      setLocalError("");
      onChange(d.hotkey);
      stop(true, "Shortcut saved.");
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [recording, onChange]);

  const message = localError || error;
  const advice = hotkeyAdvice(value, isWindows() ? "windows" : "other");
  return (
    <div className="flex flex-col gap-2">
      <Button
        ref={buttonRef}
        variant="outline"
        size="sm"
        className="w-fit"
        aria-pressed={recording}
        onBlur={() => {
          if (recording) {
            setRecording(false);
            setAnnounce("Recording cancelled.");
          }
        }}
        onClick={() => {
          setLocalError("");
          setAnnounce(recording ? "Recording cancelled." : "Recording. Press a key combination, or Escape to cancel.");
          setRecording((r) => !r);
        }}
      >
        {recording ? "Press keys… (Esc cancels)" : (idleLabel ?? <HotkeyKbd hotkey={value} />)}
      </Button>
      <span className="sr-only" role="status" aria-live="polite">
        {announce}
      </span>
      {message && (
        <p role="alert" className="text-xs text-fail">
          {message}
        </p>
      )}
      {!message && advice && <p className="text-xs text-muted-foreground">{advice}</p>}
    </div>
  );
}
