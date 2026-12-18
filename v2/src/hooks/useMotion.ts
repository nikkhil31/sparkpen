import { useEffect } from "react";

/** Pause loops while hidden to the tray; flag platforms where blur filters are costly. */
export function useMotion() {
  useEffect(() => {
    const root = document.documentElement;
    const sync = () => {
      if (document.visibilityState === "hidden") root.setAttribute("data-paused", "");
      else root.removeAttribute("data-paused");
    };
    sync();
    document.addEventListener("visibilitychange", sync);
    // WebKitGTK handles backdrop-filter and large blurs poorly.
    if (/Linux/i.test(navigator.userAgent) && !/Android/i.test(navigator.userAgent)) {
      root.setAttribute("data-lowfx", "");
    }
    return () => document.removeEventListener("visibilitychange", sync);
  }, []);
}
