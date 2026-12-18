import { useCallback, useEffect, useRef, useState } from "react";
import { api, type Settings } from "@/lib/api";

export type SaveState = "idle" | "saving" | "saved" | "error";

/**
 * Autosave contract: changes are applied optimistically, saved after a short debounce (or
 * immediately), and the UI adopts whatever Rust returns — it clamps values and re-registers the
 * hotkey, so the stored value is the truth. On failure the last known-good value comes back.
 */
export function useSettings() {
  const [settings, setSettings] = useState<Settings | null>(null);
  const [saveState, setSaveState] = useState<SaveState>("idle");
  const [error, setError] = useState("");
  const good = useRef<Settings | null>(null);
  const pending = useRef<Settings | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const idleTimer = useRef<number | undefined>(undefined);

  useEffect(() => {
    api
      .getSettings()
      .then((s) => {
        good.current = s;
        setSettings(s);
      })
      .catch((e) => {
        setError(String(e));
        setSaveState("error");
      });
  }, []);

  const flush = useCallback(async (): Promise<string | null> => {
    const next = pending.current;
    if (!next) return null;
    window.clearTimeout(idleTimer.current);
    setSaveState("saving");
    try {
      const stored = await api.saveSettings(next);
      good.current = stored;
      // Adopt Rust's version only if the user has not changed anything since.
      if (pending.current === next) {
        pending.current = null;
        setSettings(stored);
      }
      setError("");
      setSaveState("saved");
      idleTimer.current = window.setTimeout(() => setSaveState("idle"), 1500);
      return null;
    } catch (e) {
      // Only roll back if nothing newer is waiting: a failed save A must not discard an edit B
      // made while A was in flight (B's own timer is still going to save it).
      if (pending.current === next) {
        pending.current = null;
        setSettings(good.current);
      }
      setError(String(e));
      setSaveState("error");
      return String(e);
    }
  }, []);

  /** Apply a patch. `now` saves immediately and resolves with an error message, or null. */
  const commit = useCallback(
    (patch: Partial<Settings>, mode: "debounce" | "now" = "debounce"): Promise<string | null> => {
      const base = pending.current ?? good.current;
      if (!base) return Promise.resolve(null);
      const next = { ...base, ...patch };
      pending.current = next;
      setSettings(next);
      window.clearTimeout(timer.current);
      if (mode === "now") return flush();
      timer.current = window.setTimeout(flush, 400);
      return Promise.resolve(null);
    },
    [flush],
  );

  return { settings, saveState, error, commit };
}
