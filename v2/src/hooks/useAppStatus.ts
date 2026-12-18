import { useCallback, useEffect, useState } from "react";
import { api, onEvent, type AppStatus, type LastFix } from "@/lib/api";

/** App health: refreshed on mount, when the window regains focus, and after every real fix. */
export function useAppStatus() {
  const [status, setStatus] = useState<AppStatus | null>(null);

  const refresh = useCallback(() => {
    api
      .appStatus()
      .then(setStatus)
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    window.addEventListener("focus", refresh);
    let off: (() => void) | undefined;
    onEvent<LastFix>("fix-finished", (last) => {
      setStatus((s) => (s ? { ...s, last_fix: last } : s));
      refresh();
    }).then((f) => (off = f));
    return () => {
      window.removeEventListener("focus", refresh);
      off?.();
    };
  }, [refresh]);

  return { status, refresh };
}
