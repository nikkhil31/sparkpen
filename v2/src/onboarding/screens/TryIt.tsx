import { useEffect, useRef, useState } from "react";
import { Button } from "@/components/ui/button";
import { Textarea } from "@/components/ui/input";
import { DiffView, useDiff } from "@/components/DiffView";
import { keyLabels } from "@/components/Kbd";
import { onEvent, type LastFix, type Settings } from "@/lib/api";
import { usePreview } from "@/hooks/usePreview";
import { COPY } from "../copy";
import { Card, Frame, Notice, NumberedSteps, Pill, SampleDiff } from "../Frame";
import { isFirstRealFix } from "../steps";
import type { OnboardingCtl } from "../useOnboarding";

type View = "waiting" | "done" | "practice";

/**
 * Step 5. The real try has NO text box: a real fix needs another app focused (the hotkey copies
 * from, and pastes into, the frontmost app), so anything typeable here would invite exactly the
 * case Rust refuses. The practice box is the only input, and it never touches the clipboard.
 */
export function TryIt({
  ctl,
  settings,
  hotkeySignal,
}: {
  ctl: OnboardingCtl;
  settings: Settings;
  /** Bumps when the hotkey was pressed while this window was focused (no real fix happened). */
  hotkeySignal: number;
}) {
  const [view, setView] = useState<View>("waiting");
  const [fixedMs, setFixedMs] = useState<number | null>(null);

  // The first real fix: the event, not polling.
  useEffect(() => {
    let off: (() => void) | undefined;
    let alive = true;
    onEvent<LastFix>("fix-finished", (fix) => {
      if (alive && isFirstRealFix("try", fix)) {
        setFixedMs(fix.elapsed_ms);
        setView("done");
      }
    }).then((f) => (alive ? (off = f) : f()));
    return () => {
      alive = false;
      off?.();
    };
  }, []);

  // Pressing the hotkey in this window ran nothing real; show where it works instead. Only a
  // press made while this screen is showing counts: one from an earlier step (testing the new
  // combo on the hotkey step) must not open the practice box.
  const seenSignal = useRef(hotkeySignal);
  useEffect(() => {
    if (hotkeySignal === seenSignal.current) return;
    seenSignal.current = hotkeySignal;
    setView((v) => (v === "done" ? v : "practice"));
  }, [hotkeySignal]);

  const back = (
    <Button variant="ghost" size="lg" onClick={view === "practice" ? () => setView("waiting") : ctl.back}>
      {view === "practice" ? COPY.try.backToReal : COPY.common.back}
    </Button>
  );

  if (view === "done") {
    const c = COPY.try;
    return (
      <Frame
        ctl={ctl}
        title={c.doneTitle}
        lead={c.doneLead}
        canSkip={false}
        hero={
          <div className="flex h-28 items-center justify-center rounded-3xl bg-[radial-gradient(circle_at_50%_50%,rgb(139_108_255/0.22),transparent_68%)]">
            <span className="star !size-16" aria-hidden />
          </div>
        }
        footer={
          <>
            {back}
            <span className="flex-1" />
            <Button size="lg" onClick={ctl.next}>
              {COPY.common.continue}
            </Button>
          </>
        }
      >
        <div role="status" className="grid gap-3.5">
          <SampleDiff />
          {fixedMs !== null && <Pill tone="ok">Fixed in {(fixedMs / 1000).toFixed(1)} s</Pill>}
        </div>
      </Frame>
    );
  }

  if (view === "practice") {
    return (
      <Frame
        ctl={ctl}
        title={COPY.try.practiceTitle}
        lead={COPY.try.practiceLead}
        footer={
          <>
            {back}
            <span className="flex-1" />
            <Button size="lg" onClick={ctl.next}>
              {COPY.common.continue}
            </Button>
          </>
        }
      >
        <Practice settings={settings} />
      </Frame>
    );
  }

  const c = COPY.try;
  return (
    <Frame
      ctl={ctl}
      title={c.title}
      lead={c.lead}
      footer={
        <>
          {back}
          <span className="flex-1" />
          <Button size="lg" variant="outline" onClick={ctl.next}>
            {c.skip}
          </Button>
        </>
      }
    >
      <Card>
        <NumberedSteps
          items={[
            c.s1,
            c.s2,
            <span key="k" className="inline-flex flex-wrap items-center gap-1">
              {c.s3}
              {keyLabels(settings.hotkey).map((k, i) => (
                <kbd
                  key={i}
                  className="inline-flex h-6 min-w-6 items-center justify-center rounded-md border border-b-2 border-separator bg-card-solid px-1.5 text-[13px] font-semibold"
                >
                  {k}
                </kbd>
              ))}
            </span>,
          ]}
        />
      </Card>
      <Card soft>
        <div role="status" className="flex items-center gap-3">
          <span className="star" data-spinning="true" aria-hidden />
          <div>
            <h2 className="font-semibold">{c.waitingTitle}</h2>
            <p className="text-[13px] text-muted-foreground">{c.waitingHint}</p>
          </div>
        </div>
      </Card>
      <p className="text-[13px] text-muted-foreground">
        {c.fallbackBefore}
        <button
          type="button"
          onClick={() => setView("practice")}
          className="cursor-pointer font-semibold text-primary underline"
        >
          {c.fallbackLink}
        </button>
        {c.fallbackAfter}
      </p>
    </Frame>
  );
}

function Practice({ settings }: { settings: Settings }) {
  const c = COPY.try;
  const [text, setText] = useState<string>(c.practiceSample);
  const { state, run } = usePreview();
  const done = state.kind === "done" ? state : null;
  const diff = useDiff(done?.input ?? "", done?.result.fixed ?? "");
  const working = state.kind === "working";

  return (
    <>
      <Card>
        <label htmlFor="practice" className="text-[13px] font-semibold">
          {c.practiceLabel}
        </label>
        <Textarea
          id="practice"
          value={text}
          onChange={(e) => setText(e.target.value)}
          className="min-h-24 resize-none"
        />
        <Button size="lg" className="w-full" disabled={working || !text.trim()} onClick={() => run(text, settings, "")}>
          {working ? "Fixing…" : c.practiceFix}
        </Button>
      </Card>
      <div aria-live="polite">
        {done && (
          <Card soft>
            <p className="text-[11px] font-bold uppercase tracking-wider text-muted-foreground">Result</p>
            <DiffView diff={diff} />
          </Card>
        )}
        {state.kind === "error" && (
          <p role="alert" className="text-sm text-fail">
            {state.message}
          </p>
        )}
      </div>
      <Notice tone="info">{c.practiceNote}</Notice>
    </>
  );
}
