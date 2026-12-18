import { useCallback, useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { api, type AccessibilityStatus } from "@/lib/api";
import { APP_NAME, COPY, staleHint } from "../copy";
import { Card, Frame, Notice, NumberedSteps, Pill } from "../Frame";
import { nextStep, permissionReady, permissionView, showLauncherNotes } from "../steps";
import type { OnboardingCtl } from "../useOnboarding";

const POLL_MS = 1500;

/**
 * Step 3 (macOS only): Accessibility. Polls a cheap status command while it is showing, so the
 * screen turns green the moment the user flips the switch in System Settings. macOS applies the
 * grant only to a process that starts afterwards, so "granted" can still mean "restart first";
 * progress is saved before the restart so the flow resumes at the next step.
 */
export function Permission({ ctl }: { ctl: OnboardingCtl }) {
  const c = COPY.permission;
  const [a, setA] = useState<AccessibilityStatus | null>(null);

  const poll = useCallback(() => {
    api
      .accessibilityStatus()
      .then(setA)
      .catch(() => {});
  }, []);
  useEffect(() => {
    poll();
    const t = window.setInterval(poll, POLL_MS);
    window.addEventListener("focus", poll);
    return () => {
      window.clearInterval(t);
      window.removeEventListener("focus", poll);
    };
  }, [poll]);

  const view = a ? permissionView(a) : "missing";
  // Waiting a while on a switch that is already on usually means a stale entry from an older build.
  const [waitedLong, setWaitedLong] = useState(false);
  useEffect(() => {
    if (view !== "missing") {
      setWaitedLong(false);
      return;
    }
    const t = window.setTimeout(() => setWaitedLong(true), c.staleAfterMs);
    return () => window.clearTimeout(t);
  }, [view, c.staleAfterMs]);
  const ready = a ? permissionReady(a) : false;
  const app = a?.launcher ?? APP_NAME;
  // Only a developer run (a terminal or an editor) needs the extra "started by <app>" notes.
  const fromOtherApp = showLauncherNotes(a);

  async function restart() {
    // Save the NEXT step first: after the restart the permission is applied, so resume past it.
    const n = ctl.step ? nextStep(ctl.steps, ctl.step) : null;
    if (n) await api.setOnboarding(n, false).catch(() => {});
    await api.restartApp().catch(() => {});
  }

  const footer = (
    <>
      <Button variant="ghost" size="lg" onClick={ctl.back}>
        {COPY.common.back}
      </Button>
      <span className="flex-1" />
      <Button size="lg" onClick={ctl.next} disabled={!ready}>
        {COPY.common.continue}
      </Button>
    </>
  );

  if (view === "restart") {
    return (
      <Frame ctl={ctl} title={c.restartTitle} lead={c.restartLead} footer={footer}>
        <div role="status">
          <Pill tone="info">{c.restartPill}</Pill>
        </div>
        <Card>
          <h2 className="font-semibold">What happens next</h2>
          <NumberedSteps items={[`${APP_NAME} closes and opens again.`, c.restartNext]} />
        </Card>
        <Button size="lg" className="w-full" onClick={restart}>
          {c.restartButton}
        </Button>
        {fromOtherApp && (
          <p className="text-xs text-muted-foreground">
            Started from a terminal? Closing the app ends that run. Start it again and the welcome picks up here.
          </p>
        )}
      </Frame>
    );
  }

  if (view === "granted") {
    return (
      <Frame ctl={ctl} title={c.grantedTitle} lead={c.grantedLead} footer={footer}>
        <div role="status">
          <Pill tone="ok">Allowed for {app}</Pill>
        </div>
        <Card soft>
          <div className="flex items-center gap-3">
            <span className="star !size-10" aria-hidden />
            <p className="text-sm text-muted-foreground">{c.grantedNote}</p>
          </div>
        </Card>
        <p className="text-xs text-muted-foreground">{c.revoke}</p>
      </Frame>
    );
  }

  return (
    <Frame ctl={ctl} title={c.title} lead={c.lead} footer={footer}>
      <Card>
        <NumberedSteps
          items={[
            c.stepsOpen,
            <>
              Turn on <strong>{app}</strong> in the list.
            </>,
            c.stepsBack,
          ]}
        />
      </Card>
      {fromOtherApp && (
        <Notice tone="info">
          {APP_NAME} was started by <strong>{app}</strong>, so that is the app macOS asks you to allow. A packaged
          install lists <strong>{APP_NAME}</strong> instead.
        </Notice>
      )}
      <div role="status">
        <Pill tone="warn">{c.waiting}</Pill>
      </div>
      <div role="status">{waitedLong && <Notice tone="info">{staleHint(app)}</Notice>}</div>
      <Button size="lg" className="w-full" onClick={() => void api.openAccessibilitySettings().catch(() => {})}>
        {c.open}
      </Button>
    </Frame>
  );
}
