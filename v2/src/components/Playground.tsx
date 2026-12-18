import { useEffect, useMemo, useRef, useState } from "react";
import { CircleCheck, Copy, OctagonAlert, Sparkles, TriangleAlert } from "lucide-react";
import { Button } from "@/components/ui/button";
import { Group, Section } from "@/components/ui/group";
import { Textarea } from "@/components/ui/input";
import { Kbd, MOD_ENTER } from "@/components/Kbd";
import { DiffView, useDiff } from "@/components/DiffView";
import { ThinkingShimmer } from "@/components/ThinkingShimmer";
import { usePreview } from "@/hooks/usePreview";
import { styleLabel, type Settings } from "@/lib/api";
import { providerName } from "@/lib/providers";
import { cn } from "@/lib/utils";
import type { Dest } from "@/components/StatusHero";

const SAMPLES: { label: string; text: string }[] = [
  { label: "Typos", text: "their going to the libary tomorow, me and him." },
  {
    label: "Run-on",
    text: "i dont know what to do about this we tried everything and nothing works so now were stuck and teh deadline is monday",
  },
  {
    label: "Mixed register",
    text: "Hey, I wanted to reach out cause I recieve your email and dont think we should proceeed yet.",
  },
];

const HARD_CAP = 2000;

function ResultBody({
  state,
  input,
  styleKey,
  settings,
  onCancel,
  go,
  retry,
}: {
  state: ReturnType<typeof usePreview>["state"];
  input: string;
  styleKey: string;
  settings: Settings;
  onCancel: () => void;
  go: (d: Dest) => void;
  retry: () => void;
}) {
  const [mode, setMode] = useState<"changes" | "final">("changes");
  const done = state.kind === "done" ? state : null;
  const diff = useDiff(done?.input ?? "", done?.result.fixed ?? "");
  const stale = done && (done.input !== input || done.styleKey !== styleKey);

  if (state.kind === "idle") {
    return <p className="p-3 text-muted-foreground">The fix will appear here, with every change marked.</p>;
  }
  if (state.kind === "working") {
    return (
      <ThinkingShimmer
        startedAt={state.startedAt}
        lines={Math.ceil(input.length / 60)}
        timeoutSecs={settings.timeout_secs}
        onCancel={onCancel}
      />
    );
  }
  if (state.kind === "error") {
    const timeout = state.type === "timeout";
    return (
      <div role="alert" className="fade-in grid gap-1 p-3">
        <p className={cn("flex items-center gap-2 font-medium", timeout ? "text-warn" : "text-fail")}>
          {timeout ? <TriangleAlert className="size-4" aria-hidden /> : <OctagonAlert className="size-4" aria-hidden />}
          {state.message}
        </p>
        <p className="text-xs text-muted-foreground">
          {timeout ? "Raise the limit in General or pick a faster provider. " : ""}Your text is untouched.
        </p>
        <div className="mt-1 flex gap-2">
          {timeout && (
            <Button size="sm" variant="outline" onClick={retry}>
              Try again
            </Button>
          )}
          {state.type === "provider" && (
            <Button size="sm" variant="outline" onClick={() => go("ai")}>
              Open AI
            </Button>
          )}
          {timeout && (
            <Button size="sm" variant="ghost" onClick={() => go("general")}>
              Open General
            </Button>
          )}
        </div>
      </div>
    );
  }

  // done
  const r = done!.result;
  const unchanged = diff.changes === 0;
  return (
    <div className={cn("fade-in grid gap-2 p-3", stale && "opacity-50")}>
      {unchanged ? (
        <p className="flex items-center gap-2 font-medium text-ok">
          <CircleCheck className="size-4" aria-hidden /> Already correct, nothing to change.
        </p>
      ) : (
        <>
          <div className="flex items-center justify-between gap-2">
            <div role="group" aria-label="Result view" className="flex gap-1 text-xs">
              {(["changes", "final"] as const).map((m) => (
                <button
                  key={m}
                  type="button"
                  aria-pressed={mode === m}
                  onClick={() => setMode(m)}
                  className={cn(
                    "cursor-pointer rounded-full px-2.5 py-1 font-medium",
                    mode === m ? "bg-primary text-primary-foreground" : "text-muted-foreground hover:text-foreground",
                  )}
                >
                  {m === "changes" ? "Changes" : "Final"}
                </button>
              ))}
            </div>
            <Button size="sm" variant="ghost" onClick={() => navigator.clipboard?.writeText(r.fixed)}>
              <Copy className="size-3.5" aria-hidden /> Copy
            </Button>
          </div>
          {mode === "changes" ? (
            <DiffView diff={diff} />
          ) : (
            <p className="whitespace-pre-wrap break-words leading-relaxed">{r.fixed}</p>
          )}
        </>
      )}
      <p className="text-xs text-muted-foreground">
        <span className="text-ok">✓</span>{" "}
        {unchanged ? "No changes" : `${diff.changes} change${diff.changes === 1 ? "" : "s"}`} ·{" "}
        {(r.elapsed_ms / 1000).toFixed(1)}s · {providerName(r.provider)} {r.model} · style: {styleLabel(settings)}
      </p>
      <span className="sr-only" role="status">
        {unchanged
          ? "Already correct."
          : `Fixed: ${diff.changes} changes in ${(r.elapsed_ms / 1000).toFixed(1)} seconds.`}
      </span>
      {stale && (
        <p className="text-xs text-warn">
          Text or style changed. Press <Kbd keys={MOD_ENTER} className="mx-0.5" /> to re-run.
        </p>
      )}
    </div>
  );
}

export function Playground({
  settings,
  go,
  runSignal,
  onWorking,
}: {
  settings: Settings;
  go: (d: Dest) => void;
  runSignal: number;
  onWorking: (w: boolean) => void;
}) {
  const [text, setText] = useState("");
  const { state, run, cancel } = usePreview();
  const area = useRef<HTMLTextAreaElement>(null);
  const limit = Math.min(settings.max_chars, HARD_CAP);
  const styleKey = JSON.stringify([settings.style, settings.prompt_extra, settings.provider]);
  const working = state.kind === "working";
  const empty = text.trim().length === 0;
  const over = text.length > limit;

  useEffect(() => onWorking(working), [working, onWorking]);

  const fix = () => {
    if (empty || over || working) return;
    run(text, settings, styleKey);
  };

  // The global hotkey pressed while this window is focused runs the playground instead of a
  // real fix (the real fix would read from our own webview).
  const first = useRef(true);
  useEffect(() => {
    if (first.current) {
      first.current = false;
      return;
    }
    const el = area.current;
    const sel = el && el.selectionStart !== el.selectionEnd ? text.slice(el.selectionStart, el.selectionEnd) : text;
    if (sel.trim() && sel.length <= limit && !working) run(sel, settings, styleKey);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [runSignal]);

  const counterColor = useMemo(
    () => (over ? "text-fail" : text.length > limit * 0.9 ? "text-warn" : "text-muted-foreground"),
    [over, text.length, limit],
  );

  return (
    <Section title="Try it">
      <Group className={cn("p-2.5", working && "glow-ring")} data-active={working}>
        <div className="grid gap-2">
          <label htmlFor="try-input" className="sr-only">
            Your text
          </label>
          <Textarea
            id="try-input"
            ref={area}
            rows={3}
            value={text}
            placeholder="Paste or type something to correct…"
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                fix();
              }
            }}
            aria-describedby="try-count"
            aria-keyshortcuts="Control+Enter Meta+Enter"
            className="min-h-[68px]"
          />
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-3">
              <select
                aria-label="Insert a sample"
                value=""
                onChange={(e) => e.target.value && setText(SAMPLES[Number(e.target.value)].text)}
                className="h-8 cursor-pointer rounded-md border border-input bg-card-solid/60 px-2 text-xs"
              >
                <option value="">Sample…</option>
                {SAMPLES.map((s, i) => (
                  <option key={s.label} value={i}>
                    {s.label}
                  </option>
                ))}
              </select>
              <span id="try-count" className={cn("text-xs tabular-nums", counterColor)}>
                {text.length} / {limit}
                {over && " — too long for a preview"}
              </span>
            </div>
            <Button variant="glow" size="default" onClick={fix} disabled={empty || over || working}>
              <Sparkles className="size-4" aria-hidden />
              {working ? "Fixing…" : "Fix it"}
              {!working && <Kbd keys={MOD_ENTER} />}
            </Button>
          </div>

          <div
            aria-live="polite"
            aria-busy={working}
            className={cn(
              "h-[132px] overflow-y-auto rounded-md border border-separator bg-card-solid/50",
              state.kind === "done" && "flash-ok",
            )}
          >
            <ResultBody
              state={state}
              input={text}
              styleKey={styleKey}
              settings={settings}
              onCancel={cancel}
              go={go}
              retry={fix}
            />
          </div>
        </div>
      </Group>
    </Section>
  );
}
