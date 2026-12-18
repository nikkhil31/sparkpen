import { useEffect, useRef } from "react";
import { Check, Info, TriangleAlert } from "lucide-react";
import { cn } from "@/lib/utils";
import { COPY } from "./copy";
import type { OnboardingCtl } from "./useOnboarding";

/**
 * The chrome around every step: progress dots and "Skip setup" on top, a footer for the step's
 * buttons. The heading takes focus when the step appears, so keyboard and VoiceOver users land
 * on the new content instead of the old button.
 */
export function Frame({
  ctl,
  title,
  lead,
  footer,
  children,
  canSkip = true,
  hero,
}: {
  ctl: OnboardingCtl;
  title: string;
  lead?: React.ReactNode;
  footer: React.ReactNode;
  children?: React.ReactNode;
  canSkip?: boolean;
  hero?: React.ReactNode;
}) {
  const h1 = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    h1.current?.focus({ preventScroll: true });
  }, [title]);

  const { index, total } = ctl.position;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex min-h-11 shrink-0 items-center justify-between px-6">
        <ol aria-label={`Step ${index + 1} of ${total}`} className="flex gap-1.5">
          {Array.from({ length: total }, (_, i) => (
            <li
              key={i}
              aria-current={i === index ? "step" : undefined}
              className={cn(
                "h-1 w-5 rounded-full",
                i < index ? "bg-primary/55" : i === index ? "bg-primary" : "bg-separator",
              )}
            />
          ))}
        </ol>
        {canSkip && (
          <button
            type="button"
            onClick={ctl.finish}
            className="-mr-2 min-h-11 cursor-pointer rounded px-2 text-xs text-muted-foreground underline underline-offset-2 hover:text-foreground"
          >
            {COPY.common.skipSetup}
          </button>
        )}
      </div>

      <main className="fade-in flex min-h-0 flex-1 flex-col gap-3.5 overflow-y-auto px-6 pb-4 pt-2">
        {hero}
        <h1 ref={h1} tabIndex={-1} className="text-[26px] font-bold leading-tight tracking-tight outline-none">
          {title}
        </h1>
        {lead && <p className="text-[15px] leading-normal text-muted-foreground">{lead}</p>}
        {children}
      </main>

      <footer className="flex shrink-0 items-center gap-2.5 border-t border-separator px-6 pb-5 pt-3.5">
        {footer}
      </footer>
    </div>
  );
}

/** Status line: icon plus words, never color alone. */
export function Pill({ tone, children }: { tone: "ok" | "warn" | "info"; children: React.ReactNode }) {
  const Icon = tone === "ok" ? Check : tone === "warn" ? TriangleAlert : Info;
  return (
    <span
      className={cn(
        "inline-flex w-fit items-center gap-2 rounded-full px-3.5 py-2 text-[13px] font-semibold",
        tone === "ok" && "bg-diff-add-bg text-diff-add-fg",
        tone === "warn" && "bg-amber-bg text-amber",
        tone === "info" && "bg-primary/12 text-primary",
      )}
    >
      <Icon className="size-4 shrink-0" aria-hidden />
      {children}
    </span>
  );
}

export function Notice({ tone, role, children }: { tone: "warn" | "info"; role?: "alert"; children: React.ReactNode }) {
  const Icon = tone === "warn" ? TriangleAlert : Info;
  return (
    <div
      role={role}
      className={cn(
        "flex gap-2.5 rounded-xl p-3 text-[13px] leading-snug",
        tone === "warn" ? "bg-amber-bg text-amber" : "bg-primary/12 text-primary",
      )}
    >
      <Icon className="mt-px size-4 shrink-0" aria-hidden />
      <span>{children}</span>
    </div>
  );
}

export function Card({ children, soft, className }: { children: React.ReactNode; soft?: boolean; className?: string }) {
  return (
    <div
      className={cn(
        "grid gap-3 rounded-[14px] border p-4",
        soft ? "border-transparent bg-muted" : "border-separator bg-group",
        className,
      )}
    >
      {children}
    </div>
  );
}

export function NumberedSteps({ items }: { items: React.ReactNode[] }) {
  return (
    <ol className="grid gap-3">
      {items.map((it, i) => (
        <li key={i} className="flex items-start gap-3 text-sm">
          <span className="inline-flex size-6 shrink-0 items-center justify-center rounded-full bg-primary/12 text-[13px] font-bold text-primary">
            {i + 1}
          </span>
          <span>{it}</span>
        </li>
      ))}
    </ol>
  );
}

/** The before/after sample used on the welcome and first-fix screens. */
export function SampleDiff() {
  const c = COPY.welcome;
  return (
    <Card soft>
      <div>
        <p className="text-[11px] font-bold uppercase tracking-wider text-muted-foreground">Before</p>
        <p>
          <del className="rounded-sm bg-diff-del-bg px-0.5 text-diff-del-fg">{c.before}</del>
          {c.rest}
        </p>
      </div>
      <div>
        <p className="text-[11px] font-bold uppercase tracking-wider text-muted-foreground">After</p>
        <p>
          <ins className="rounded-sm bg-diff-add-bg px-0.5 font-semibold text-diff-add-fg no-underline">{c.after}</ins>
          {c.rest}
        </p>
      </div>
    </Card>
  );
}
