import { useEffect, useRef, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { api, openLink, type DiagField } from "@/lib/api";
import {
  CATEGORIES,
  crashLines,
  issueUrl,
  mailtoUrl,
  reportText,
  SUPPORT_EMAIL,
  type CategoryId,
  type Report,
} from "@/lib/report";

/**
 * "Report a problem": shows exactly what would be attached, lets the user drop any line and add
 * their own words, then opens a prefilled GitHub issue or email. Sparkpen sends nothing itself.
 * Where neither opens, "Copy report" is the way out.
 */
export function ReportProblem({
  onClose,
  initialCategory = "shortcut",
}: {
  onClose: () => void;
  initialCategory?: CategoryId;
}) {
  // The panel sits low on its pane, and the crash prompt that opens it is at the top.
  const panel = useRef<HTMLDivElement>(null);
  useEffect(() => {
    // Braces on purpose: newer webviews return a promise here, which React would take as cleanup.
    void panel.current?.scrollIntoView({ block: "nearest" });
  }, []);
  const [fields, setFields] = useState<DiagField[] | null>(null);
  const [removed, setRemoved] = useState<Set<string>>(new Set());
  const [note, setNote] = useState("");
  const [category, setCategory] = useState<CategoryId>(initialCategory);
  const [crash, setCrash] = useState<string | null>(null);
  const [withCrash, setWithCrash] = useState(true);

  useEffect(() => {
    api
      .crashReport()
      .then(setCrash)
      .catch(() => {});
    api
      .diagnosticsPreview()
      .then(setFields)
      .catch(() => setFields([]));
  }, []);

  function toggle(key: string) {
    setRemoved((r) => {
      const n = new Set(r);
      if (!n.delete(key)) n.add(key);
      return n;
    });
  }

  const report = (f: DiagField[]): Report => ({
    fields: f,
    removed,
    note,
    category,
    crash: withCrash ? crash : null,
  });

  /** An attached crash has left the app, so stop asking about it. */
  function sent() {
    if (crash && withCrash) void api.dismissCrashReport().catch(() => {});
  }

  async function open(url: (r: Report) => string, failed: string) {
    if (!fields) return;
    try {
      await openLink(url(report(fields)));
      sent();
    } catch {
      toast.error(failed);
    }
  }

  async function copy() {
    if (!fields) return;
    try {
      await navigator.clipboard.writeText(reportText(report(fields)));
      toast.success("Report copied.");
      sent();
    } catch {
      toast.error("Could not copy the report.");
    }
  }

  return (
    <div
      ref={panel}
      className="grid gap-3 rounded-[10px] border border-separator bg-group p-3 text-[13px]"
      data-testid="report-panel"
    >
      <label className="grid gap-1">
        <span className="font-medium">What went wrong?</span>
        <select
          className="h-8 rounded-md border border-separator bg-background px-2"
          value={category}
          onChange={(e) => setCategory(e.target.value as CategoryId)}
        >
          {CATEGORIES.map((c) => (
            <option key={c.id} value={c.id}>
              {c.label}
            </option>
          ))}
        </select>
      </label>
      <label className="grid gap-1">
        <span className="font-medium">Tell us more (optional)</span>
        <textarea
          className="min-h-16 rounded-md border border-separator bg-background p-2"
          value={note}
          maxLength={1000}
          onChange={(e) => setNote(e.target.value)}
          placeholder="Do not paste private text or keys."
        />
      </label>
      <div className="grid gap-1">
        <span className="font-medium">Added automatically. Untick anything you do not want to send.</span>
        {fields === null ? (
          <span className="text-muted-foreground">Loading…</span>
        ) : (
          <ul className="grid gap-0.5">
            {fields.map((f) => (
              <li key={f.key}>
                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={!removed.has(f.key)} onChange={() => toggle(f.key)} />
                  <span className="text-muted-foreground">{f.label}:</span>
                  <span>{f.value}</span>
                </label>
              </li>
            ))}
            {crash && (
              <li>
                <label className="flex items-center gap-2">
                  <input type="checkbox" checked={withCrash} onChange={() => setWithCrash((v) => !v)} />
                  <span className="text-muted-foreground">Last crash report</span>
                </label>
                {withCrash && (
                  <pre
                    // eslint-disable-next-line jsx-a11y/no-noninteractive-tabindex -- a scroll box needs keyboard access
                    tabIndex={0}
                    aria-label="Crash report contents"
                    className="mt-1 max-h-32 overflow-auto rounded-md border border-separator bg-background p-2 text-[11px]"
                  >
                    {crashLines(crash).join("\n")}
                  </pre>
                )}
              </li>
            )}
          </ul>
        )}
      </div>
      <p className="text-xs text-muted-foreground">
        GitHub issues are public. You can read and edit the report before posting. Sparkpen never attaches your text,
        API keys or log files.
      </p>
      <div className="flex flex-wrap gap-2">
        <Button
          size="sm"
          onClick={() => void open(issueUrl, "Could not open GitHub. Use Copy report instead.")}
          disabled={fields === null}
        >
          Open GitHub issue
        </Button>
        <Button
          size="sm"
          variant="outline"
          onClick={() =>
            void open(mailtoUrl, `Could not open a mail app. Use Copy report and email it to ${SUPPORT_EMAIL}.`)
          }
          disabled={fields === null}
        >
          Email support
        </Button>
        <Button size="sm" variant="outline" onClick={copy} disabled={fields === null}>
          Copy report
        </Button>
        <span className="flex-1" />
        <Button size="sm" variant="ghost" onClick={onClose}>
          Close
        </Button>
      </div>
    </div>
  );
}
