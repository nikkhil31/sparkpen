import { Check, TriangleAlert } from "lucide-react";
import type { SaveState } from "@/hooks/useSettings";

export function SaveIndicator({ state, error }: { state: SaveState; error: string }) {
  return (
    <div role="status" aria-live="polite" className="min-w-24 text-right text-xs">
      {state === "saving" && <span className="text-muted-foreground">Saving…</span>}
      {state === "saved" && (
        <span className="fade-in inline-flex items-center gap-1 text-ok">
          <Check className="size-3.5" aria-hidden /> Saved
        </span>
      )}
      {state === "error" && (
        <span className="inline-flex items-center gap-1 text-fail" title={error}>
          <TriangleAlert className="size-3.5" aria-hidden /> Couldn't save
        </span>
      )}
    </div>
  );
}
