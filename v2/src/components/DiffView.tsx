import { useMemo } from "react";
import { diffWords, type DiffResult } from "@/lib/diff";

export function useDiff(before: string, after: string): DiffResult {
  return useMemo(() => diffWords(before, after), [before, after]);
}

/** Changes mode: deletions struck through, insertions highlighted, revealed in reading order. */
export function DiffView({ diff }: { diff: DiffResult }) {
  let group = -1;
  return (
    <p className="whitespace-pre-wrap break-words leading-relaxed">
      {diff.segs.map((s, i) => {
        if (s.op === "eq") return <span key={i}>{s.text}</span>;
        if (s.op === "del") group++;
        // Stagger by group, capped so a big rewrite still finishes in ~700 ms.
        const style = { "--i": Math.min(group, 11) } as React.CSSProperties;
        return s.op === "del" ? (
          <del
            key={i}
            style={style}
            className="chg chg-del rounded-sm bg-diff-del-bg px-0.5 text-diff-del-fg no-underline"
          >
            <span className="sr-only">deleted: </span>
            {s.text}
          </del>
        ) : (
          <ins key={i} style={style} className="chg rounded-sm bg-diff-add-bg px-0.5 text-diff-add-fg no-underline">
            <span className="sr-only">inserted: </span>
            {s.text}
          </ins>
        );
      })}
    </p>
  );
}
