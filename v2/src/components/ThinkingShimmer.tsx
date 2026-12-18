import { useEffect, useState } from "react";

// Same wording and thresholds as the pill (pill.ts STAGES).
const STAGES: [number, string][] = [
  [0, "reading your text…"],
  [1300, "fixing grammar…"],
  [4000, "almost done…"],
];

export function ThinkingShimmer({
  startedAt,
  lines,
  timeoutSecs,
  onCancel,
}: {
  startedAt: number;
  lines: number;
  timeoutSecs: number;
  onCancel: () => void;
}) {
  const [elapsed, setElapsed] = useState(0);
  useEffect(() => {
    const t = window.setInterval(() => setElapsed(Date.now() - startedAt), 250);
    return () => window.clearInterval(t);
  }, [startedAt]);

  let stage = STAGES[0][1];
  for (const [at, label] of STAGES) if (elapsed >= at) stage = label;
  if (elapsed > (timeoutSecs - 5) * 1000) stage = "taking longer than usual…";

  const widths = ["92%", "74%", "86%", "58%"];
  return (
    <div className="fade-in flex h-full flex-col gap-2.5 p-3">
      <div className="flex items-center justify-between text-xs text-muted-foreground">
        <span className="flex items-center gap-2">
          <span className="star !size-3.5" data-spinning="true" aria-hidden />
          {stage}
        </span>
        <span className="flex items-center gap-3">
          <span className="tabular-nums">{Math.floor(elapsed / 1000)}s</span>
          <button type="button" onClick={onCancel} className="cursor-pointer rounded-sm text-primary hover:underline">
            Cancel
          </button>
        </span>
      </div>
      <div aria-hidden="true" className="grid gap-2.5">
        {Array.from({ length: Math.min(4, Math.max(2, lines)) }, (_, i) => (
          <div key={i} className="shimmer-bar" style={{ width: widths[i % widths.length] }} />
        ))}
      </div>
    </div>
  );
}
