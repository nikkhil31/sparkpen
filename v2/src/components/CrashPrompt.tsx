import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { api } from "@/lib/api";

/**
 * Shown after a real crash. The report is only on this computer: "Review report" opens Report a
 * problem with it attached, "Dismiss" deletes it.
 */
export function CrashPrompt({ onReview }: { onReview: () => void }) {
  const [crashed, setCrashed] = useState(false);

  useEffect(() => {
    api
      .crashReport()
      .then((r) => setCrashed(r !== null))
      .catch(() => {});
  }, []);

  if (!crashed) return null;

  return (
    <div role="alert" className="mb-4 grid gap-2 rounded-[10px] border border-separator bg-group p-3 text-[13px]">
      <p className="font-semibold">Sparkpen ran into a problem.</p>
      <p className="text-muted-foreground">
        You can report it. The report has the app version, your system and where it failed, never your text or keys.
      </p>
      <div className="flex gap-2">
        <Button
          size="sm"
          onClick={() => {
            setCrashed(false);
            onReview();
          }}
        >
          Review report
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() => {
            setCrashed(false);
            void api.dismissCrashReport().catch(() => {});
          }}
        >
          Dismiss
        </Button>
      </div>
    </div>
  );
}
