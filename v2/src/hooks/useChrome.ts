import { useEffect, useState } from "react";
import { api, type Chrome } from "@/lib/api";

/** Ask Rust what the window actually is (overlay title bar? vibrancy?) and tag <html>. */
export function useChrome(): Chrome | null {
  const [chrome, setChrome] = useState<Chrome | null>(null);
  useEffect(() => {
    api
      .windowChrome()
      .then((c) => {
        const root = document.documentElement;
        root.setAttribute("data-platform", c.platform);
        if (c.vibrancy) root.setAttribute("data-vibrancy", "");
        setChrome(c);
      })
      .catch(() => {});
  }, []);
  return chrome;
}
