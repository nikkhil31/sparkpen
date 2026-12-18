// Word-level diff, hand-rolled: playground input is capped at 2000 chars (~450 tokens), so an
// LCS over the changed middle is a few hundred thousand cells at most. A library would cost
// ~30 KB for this one function.

export type Op = "eq" | "del" | "ins";
export interface Seg {
  op: Op;
  text: string;
}
export interface DiffResult {
  segs: Seg[];
  /** Number of change groups (a replacement is one change). */
  changes: number;
}

const TOKEN = /\s+|[\p{L}\p{N}'’]+|[^\s\p{L}\p{N}]/gu;
const isSpace = (t: string) => /^\s+$/.test(t);
const MAX_CELLS = 4_000_000;

function merge(segs: Seg[]): Seg[] {
  const out: Seg[] = [];
  for (const s of segs) {
    if (!s.text) continue;
    const last = out[out.length - 1];
    if (last && last.op === s.op) last.text += s.text;
    else out.push({ ...s });
  }
  return out;
}

export function diffWords(before: string, after: string): DiffResult {
  const a = before.match(TOKEN) ?? [];
  const b = after.match(TOKEN) ?? [];

  let start = 0;
  while (start < a.length && start < b.length && a[start] === b[start]) start++;
  let endA = a.length;
  let endB = b.length;
  while (endA > start && endB > start && a[endA - 1] === b[endB - 1]) {
    endA--;
    endB--;
  }
  const midA = a.slice(start, endA);
  const midB = b.slice(start, endB);

  const raw: Seg[] = [];
  for (const t of a.slice(0, start)) raw.push({ op: "eq", text: t });

  const n = midA.length;
  const m = midB.length;
  if (n === 0 || m === 0 || (n + 1) * (m + 1) > MAX_CELLS) {
    for (const t of midA) raw.push({ op: "del", text: t });
    for (const t of midB) raw.push({ op: "ins", text: t });
  } else {
    const w = m + 1;
    const dp = new Uint16Array((n + 1) * w);
    for (let i = n - 1; i >= 0; i--) {
      for (let j = m - 1; j >= 0; j--) {
        dp[i * w + j] =
          midA[i] === midB[j] ? dp[(i + 1) * w + j + 1] + 1 : Math.max(dp[(i + 1) * w + j], dp[i * w + j + 1]);
      }
    }
    let i = 0;
    let j = 0;
    while (i < n && j < m) {
      if (midA[i] === midB[j]) {
        raw.push({ op: "eq", text: midA[i] });
        i++;
        j++;
      } else if (dp[(i + 1) * w + j] >= dp[i * w + j + 1]) {
        raw.push({ op: "del", text: midA[i++] });
      } else {
        raw.push({ op: "ins", text: midB[j++] });
      }
    }
    while (i < n) raw.push({ op: "del", text: midA[i++] });
    while (j < m) raw.push({ op: "ins", text: midB[j++] });
  }
  for (const t of b.slice(endB)) raw.push({ op: "eq", text: t });

  // Fold whitespace-only equal runs sitting between two changes into both sides, so
  // "me and him" -> "he and I" reads as one replacement rather than three.
  let segs = merge(raw);
  const folded: Seg[] = [];
  for (let k = 0; k < segs.length; k++) {
    const s = segs[k];
    const prevChange = folded.length > 0 && folded[folded.length - 1].op !== "eq";
    const nextChange = k + 1 < segs.length && segs[k + 1].op !== "eq";
    if (s.op === "eq" && isSpace(s.text) && prevChange && nextChange) {
      folded.push({ op: "del", text: s.text }, { op: "ins", text: s.text });
    } else folded.push(s);
  }
  // Within each run of changes, put all deletions before all insertions.
  segs = [];
  let run: Seg[] = [];
  let changes = 0;
  const flush = () => {
    if (!run.length) return;
    changes++;
    const del = run
      .filter((r) => r.op === "del")
      .map((r) => r.text)
      .join("");
    const ins = run
      .filter((r) => r.op === "ins")
      .map((r) => r.text)
      .join("");
    if (del) segs.push({ op: "del", text: del });
    if (ins) segs.push({ op: "ins", text: ins });
    run = [];
  };
  for (const s of folded) {
    if (s.op === "eq") {
      flush();
      segs.push(s);
    } else run.push(s);
  }
  flush();
  return { segs: merge(segs), changes };
}

/** The text a user would get after applying the fix. */
export const finalText = (r: DiffResult) =>
  r.segs
    .filter((s) => s.op !== "del")
    .map((s) => s.text)
    .join("");
