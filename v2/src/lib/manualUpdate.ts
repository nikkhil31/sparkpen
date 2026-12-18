// The manual update check, for installs the updater cannot update (the Linux .deb). The Rust
// side answers with the latest published version; this turns that into what the screen says.

export interface ManualUpdate {
  latest: string;
  current: string;
  newer: boolean;
}

export type ManualDecision = { kind: "newer"; version: string; message: string } | { kind: "current"; message: string };

export function decideManual(r: ManualUpdate): ManualDecision {
  if (r.newer) return { kind: "newer", version: r.latest, message: `Version ${r.latest} is available.` };
  return { kind: "current", message: `You're up to date (version ${r.current}).` };
}
