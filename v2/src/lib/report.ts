import type { DiagField } from "./api";

/** Where "Report a problem" sends mail. Same address as the site and docs. */
export const SUPPORT_EMAIL = "support@sparkpen.app";
export const ISSUES_URL = "https://github.com/nikkhil31/sparkpen/issues/new";

export const CATEGORIES = [
  { id: "shortcut", label: "The shortcut does nothing" },
  { id: "permission", label: "Accessibility permission" },
  { id: "fix", label: "A fix was wrong" },
  { id: "other", label: "Something else" },
] as const;
export type CategoryId = (typeof CATEGORIES)[number]["id"];

/** Mail clients and OS handlers truncate long links; stay well under common limits. */
export const MAX_MAILTO = 1800;
/** GitHub refuses a new-issue URL much beyond 8 KB. */
export const MAX_ISSUE_URL = 6000;

export interface Report {
  fields: DiagField[];
  /** Keys of the fields the user unticked. */
  removed: ReadonlySet<string>;
  note: string;
  category: CategoryId;
  /** The crash report to attach (JSON from Rust), or null. */
  crash: string | null;
}

/** The details block: exactly the fields the user left in, one per line. */
export function detailsText(fields: DiagField[], removed: ReadonlySet<string>): string {
  return fields
    .filter((f) => !removed.has(f.key))
    .map((f) => `${f.label}: ${f.value}`)
    .join("\n");
}

/** A crash report as readable lines, most useful first, so trimming the end loses the least. */
export function crashLines(crash: string | null): string[] {
  if (!crash) return [];
  let c: Record<string, unknown>;
  try {
    c = JSON.parse(crash);
  } catch {
    return [];
  }
  const lines = ["app_version", "message", "location", "thread", "phase"]
    .filter((k) => typeof c[k] === "string")
    .map((k) => `${k}: ${c[k] as string}`);
  if (Array.isArray(c.frames)) lines.push(...c.frames.map((f) => `  ${String(f)}`));
  return lines;
}

function compose(r: Report, note: string, crash: string[]): string {
  const label = CATEGORIES.find((c) => c.id === r.category)?.label ?? "Something else";
  const parts = [`Problem: ${label}`];
  if (note.trim()) parts.push("", note.trim());
  const details = detailsText(r.fields, r.removed);
  if (details) parts.push("", "Details (added by Sparkpen):", details);
  if (crash.length) parts.push("", "Last crash (added by Sparkpen):", ...crash);
  return parts.join("\n");
}

/** The full report as plain text (also what "Copy report" puts on the clipboard). */
export function reportText(r: Report): string {
  return compose(r, r.note, crashLines(r.crash));
}

/**
 * Keep a link under `max`: drop crash lines from the end first, then trim the user's note.
 * The details are never cut.
 */
function fit(r: Report, max: number, url: (body: string) => string): string {
  const crash = crashLines(r.crash);
  let note = r.note;
  let out = url(compose(r, note, crash));
  while (out.length > max && (crash.length > 0 || note.length > 0)) {
    if (crash.length > 0) crash.pop();
    else {
      // By code point: half an emoji makes encodeURIComponent throw.
      const chars = Array.from(note);
      note = chars.slice(0, Math.max(0, chars.length - Math.max(20, Math.ceil((out.length - max) / 3)))).join("");
    }
    out = url(compose(r, note, crash));
  }
  return out;
}

export function mailtoUrl(r: Report, max = MAX_MAILTO): string {
  return fit(
    r,
    max,
    (body) =>
      `mailto:${SUPPORT_EMAIL}?subject=${encodeURIComponent("Sparkpen problem report")}&body=${encodeURIComponent(body)}`,
  );
}

/** A prefilled "new issue" page. The user reads it there and decides whether to post it. */
export function issueUrl(r: Report, max = MAX_ISSUE_URL): string {
  const title = CATEGORIES.find((c) => c.id === r.category)?.label ?? "Problem report";
  return fit(r, max, (body) => `${ISSUES_URL}?title=${encodeURIComponent(title)}&body=${encodeURIComponent(body)}`);
}
