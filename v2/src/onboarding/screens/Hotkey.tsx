import { useState } from "react";
import { Button } from "@/components/ui/button";
import { HotkeyRecorder } from "@/components/HotkeyRecorder";
import { keyLabels } from "@/components/Kbd";
import type { Settings } from "@/lib/api";
import { COPY, knownClash } from "../copy";
import { Card, Frame, Notice, Pill } from "../Frame";
import { useChrome } from "@/hooks/useChrome";
import type { OnboardingCtl } from "../useOnboarding";

type Commit = (p: Partial<Settings>, mode?: "debounce" | "now") => Promise<string | null>;

/** Step 4: show the hotkey, let the user change it with the recorder, warn about known clashes. */
export function Hotkey({ ctl, settings, commit }: { ctl: OnboardingCtl; settings: Settings; commit: Commit }) {
  const c = COPY.hotkey;
  const [error, setError] = useState("");
  const chrome = useChrome();
  const clash = knownClash(settings.hotkey, chrome?.platform);

  async function change(hotkey: string) {
    setError("");
    // Rust refuses a combination another app already owns and keeps the old one.
    const err = await commit({ hotkey }, "now");
    if (err) setError(err);
  }

  return (
    <Frame
      ctl={ctl}
      title={c.title}
      lead={c.lead}
      footer={
        <>
          <Button variant="ghost" size="lg" onClick={ctl.back}>
            {COPY.common.back}
          </Button>
          <span className="flex-1" />
          <Button size="lg" variant={clash ? "outline" : "default"} onClick={ctl.next}>
            {clash ? c.useAnyway : COPY.common.continue}
          </Button>
        </>
      }
    >
      <Card className="items-center justify-items-center gap-4 py-7">
        <div className="flex justify-center gap-2.5" role="img" aria-label={keyLabels(settings.hotkey).join(" ")}>
          {keyLabels(settings.hotkey).map((k, i) => (
            <kbd
              key={i}
              className="inline-flex h-14 min-w-14 items-center justify-center rounded-xl border border-b-[3px] border-separator bg-card-solid px-3 text-2xl font-semibold"
            >
              {k}
            </kbd>
          ))}
        </div>
        <HotkeyRecorder value={settings.hotkey} onChange={change} error={error} idleLabel={c.change} />
      </Card>

      {clash ? (
        <Notice tone="warn" role="alert">
          <strong>{c.clash}</strong> {clash} {"Sparkpen may not get the keypress in those apps."}
        </Notice>
      ) : (
        <Pill tone="ok">{c.free}</Pill>
      )}
      <p className="text-[13px] text-muted-foreground">{c.hint}</p>
    </Frame>
  );
}
