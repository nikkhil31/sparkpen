import { useEffect, useState } from "react";
import { toast } from "sonner";
import { Button } from "@/components/ui/button";
import { Switch } from "@/components/ui/switch";
import { useChrome } from "@/hooks/useChrome";
import { api } from "@/lib/api";
import { COPY, trayCopy } from "../copy";
import { Card, Frame } from "../Frame";
import type { OnboardingCtl } from "../useOnboarding";

/** Step 6: where the app lives, and Open at login. */
export function Finish({ ctl }: { ctl: OnboardingCtl }) {
  const c = COPY.finish;
  // Until the platform call returns, guess from the browser so Linux and Windows never flash the Mac wording.
  const chrome = useChrome();
  const guess = /Linux/.test(navigator.userAgent)
    ? "linux"
    : /Windows/.test(navigator.userAgent)
      ? "windows"
      : undefined;
  const tray = trayCopy(chrome?.platform ?? guess);
  const [autostart, setAutostart] = useState(false);

  useEffect(() => {
    api
      .getAutostart()
      .then(setAutostart)
      .catch(() => {});
  }, []);

  async function toggle(enabled: boolean) {
    setAutostart(enabled);
    try {
      await api.setAutostart(enabled);
    } catch (e) {
      setAutostart(!enabled);
      toast.error(String(e));
    }
  }

  return (
    <Frame
      ctl={ctl}
      title={c.title}
      lead={c.lead}
      canSkip={false}
      hero={
        <div className="flex h-24 items-center justify-center rounded-3xl bg-[radial-gradient(circle_at_50%_50%,rgb(139_108_255/0.22),transparent_68%)]">
          <span className="star !size-14" aria-hidden />
        </div>
      }
      footer={
        <>
          <Button variant="ghost" size="lg" onClick={ctl.back}>
            {COPY.common.back}
          </Button>
          <span className="flex-1" />
          <Button size="lg" onClick={ctl.finish}>
            {c.done}
          </Button>
        </>
      }
    >
      <Card className="gap-4">
        <div className="flex items-center gap-3">
          <span className="flex h-7 w-10 shrink-0 items-center justify-center rounded-lg bg-[#2b2b33]" aria-hidden>
            <span className="star !size-3.5" />
          </span>
          <div>
            <h2 className="font-semibold">{tray.title}</h2>
            <p className="text-[13px] text-muted-foreground">{tray.hint}</p>
          </div>
        </div>
        <div className="flex items-center gap-3">
          <div className="flex-1">
            <h2 className="font-semibold">
              <label htmlFor="onb-autostart">{c.loginTitle}</label>
            </h2>
            <p className="text-[13px] text-muted-foreground">{c.loginHint}</p>
          </div>
          <Switch id="onb-autostart" checked={autostart} onCheckedChange={toggle} />
        </div>
      </Card>
      <p className="text-[13px] text-muted-foreground">{c.again}</p>
    </Frame>
  );
}
