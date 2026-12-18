/**
 * True when the window is on Windows. Reads what Rust reported (`useChrome` tags <html> with
 * `data-platform`), not the user agent: tests and embedded webviews send misleading agents.
 */
export function isWindows(): boolean {
  return typeof document !== "undefined" && document.documentElement.dataset.platform === "windows";
}
