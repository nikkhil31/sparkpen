import { Button } from "@/components/ui/button";
import { openLink } from "@/lib/api";
import { COPY, LINUX_GUIDE_URL } from "../copy";
import { Frame, Notice, SampleDiff } from "../Frame";
import type { OnboardingCtl } from "../useOnboarding";

export function Welcome({ ctl, wayland = false }: { ctl: OnboardingCtl; wayland?: boolean }) {
  const c = COPY.welcome;
  return (
    <Frame
      ctl={ctl}
      title={c.title}
      lead={c.lead}
      hero={
        <div className="flex h-32 items-center justify-center rounded-3xl bg-[radial-gradient(circle_at_50%_50%,rgb(139_108_255/0.22),transparent_68%)]">
          <span className="star !size-16" aria-hidden />
        </div>
      }
      footer={
        <Button size="lg" className="w-full" onClick={ctl.next}>
          {c.start}
        </Button>
      }
    >
      {wayland && (
        <Notice tone="warn">
          <strong>{c.waylandTitle}.</strong> {c.waylandBody}{" "}
          <button
            type="button"
            onClick={() => void openLink(LINUX_GUIDE_URL).catch(() => {})}
            className="cursor-pointer font-medium underline"
          >
            {c.waylandGuide}
          </button>
        </Notice>
      )}
      <SampleDiff />
      <p className="text-[13px] text-muted-foreground">{c.note}</p>
    </Frame>
  );
}
