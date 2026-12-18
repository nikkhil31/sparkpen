import { useEffect, useState } from "react";
import { CircleCheck, OctagonAlert, TriangleAlert, X } from "lucide-react";
import { Button } from "@/components/ui/button";
import { HotkeyKbd } from "@/components/Kbd";
import { api, openLink, type AppStatus, type Provider } from "@/lib/api";
import { isWindows } from "@/lib/platform";
import { providerName } from "@/lib/providers";
import { LINUX_GUIDE_URL, TRAY_GUIDE_URL } from "@/onboarding/copy";
import { cn } from "@/lib/utils";

export type Dest = "ai" | "general";

interface Issue {
  severity: "fail" | "warn";
  title: string;
  detail: string;
  action?: { label: string; run: () => void };
  /** Shown on its own card when no hero already says it (warnings never reach the attention hero). */
  standalone?: boolean;
}

const WAYLAND_TITLE = "This desktop is not supported yet";

/** Problems that stop the hotkey working, highest severity first. */
export function findIssues(s: AppStatus, go: (d: Dest) => void): Issue[] {
  const issues: Issue[] = [];
  if (s.accessibility === "missing") {
    issues.push({
      severity: "fail",
      title: "Accessibility permission is off",
      detail: "macOS blocks the copy and paste Sparkpen sends. Turn it on, then restart Sparkpen.",
      action: { label: "Open System Settings", run: () => void api.openAccessibilitySettings().catch(() => {}) },
    });
  } else if (s.needs_restart) {
    issues.push({
      severity: "warn",
      standalone: true,
      title: "Permission granted — restart Sparkpen",
      detail: "macOS only applies a new Accessibility permission when the app restarts.",
      action: { label: "Restart now", run: () => void api.restartApp().catch(() => {}) },
    });
  }
  if (s.wayland) {
    issues.push({
      severity: "fail",
      title: WAYLAND_TITLE,
      detail:
        "Wayland does not let Sparkpen copy and paste for you in most apps. Sparkpen needs an X11 session: log out and, if your sign-in screen offers it, pick Ubuntu on Xorg (or an X11 desktop such as Xfce), then start it again.",
      action: { label: "Read the Linux guide", run: () => void openLink(LINUX_GUIDE_URL).catch(() => {}) },
    });
  } else if (s.input_error) {
    issues.push({ severity: "fail", title: "Copy and paste can't run", detail: s.input_error });
  }
  if (!s.tray_ok) {
    const windows = isWindows();
    const mac = !windows && s.accessibility !== "not-applicable";
    issues.push({
      severity: "warn",
      standalone: true,
      title: "No tray icon",
      detail: windows
        ? "Sparkpen is running, but its tray icon is not showing. Click the ^ arrow next to the clock, or open Sparkpen again from the Start menu to bring this window back."
        : mac
          ? "Sparkpen is running, but its menu-bar icon could not be shown. Open Sparkpen again from the Applications folder to bring this window back."
          : "Sparkpen is running, but your desktop is not showing its tray icon. Open Sparkpen again from your applications menu to bring this window back.",
      action:
        mac || windows
          ? undefined
          : { label: "Read the guide", run: () => void openLink(TRAY_GUIDE_URL).catch(() => {}) },
    });
  }
  const check = s.provider_checks.find((c) => c.provider === s.provider);
  if (check && !check.ready) {
    issues.push({
      severity: "fail",
      title: `${providerName(s.provider)} has no key`,
      detail: "Add your API key to use it.",
      action: { label: "Add a key", run: () => go("ai") },
    });
  }
  if (!s.hotkey_registered) {
    issues.push({
      severity: "fail",
      title: "The hotkey isn't registered",
      detail: "Another app may be using it.",
      action: { label: "Change hotkey", run: () => go("general") },
    });
  }
  if (s.last_fix && s.last_fix.status === "fail") {
    issues.push({ severity: "warn", title: `Last fix failed: ${s.last_fix.head}`, detail: "Your text was untouched." });
  }
  return issues;
}

function ago(ms: number, now: number): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 10) return "just now";
  if (s < 60) return `${s}s ago`;
  const m = Math.round(s / 60);
  if (m < 60) return `${m} min ago`;
  const h = Math.round(m / 60);
  return h < 24 ? `${h} h ago` : `${Math.round(h / 24)} d ago`;
}

const heroBox = "relative overflow-hidden rounded-[10px] border p-3.5";

export type HeroState = "attention" | "ready" | "loading";

/** Which hero to show. Pure, so it can be tested without rendering. */
export function heroState(
  status: AppStatus | null,
  go: (d: Dest) => void,
  /** The provider the user has chosen right now (live settings), not the last one on disk. */
  provider: Provider = status?.provider ?? "anthropic",
): HeroState {
  if (!status) return "loading";
  // Judge issues against the live provider too, so switching providers updates at once.
  return findIssues({ ...status, provider }, go).some((i) => i.severity === "fail") ? "attention" : "ready";
}

export function StatusHero({
  status,
  provider,
  go,
}: {
  status: AppStatus | null;
  provider: Provider;
  go: (d: Dest) => void;
}) {
  const [now, setNow] = useState(Date.now());
  const [dismissed, setDismissed] = useState(false);
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), 30_000);
    return () => window.clearInterval(t);
  }, []);

  const state = heroState(status, go, provider);

  const notice =
    status?.notice && !dismissed ? (
      <div
        role="status"
        className="flex items-start gap-2 rounded-[10px] border border-separator bg-group p-3 text-xs text-muted-foreground"
      >
        <span className="flex-1">{status.notice}</span>
        <button
          type="button"
          aria-label="Dismiss"
          onClick={() => {
            setDismissed(true);
            api.dismissNotice().catch(() => {});
          }}
          className="cursor-pointer rounded-sm text-muted-foreground hover:text-foreground"
        >
          <X className="size-4" aria-hidden />
        </button>
      </div>
    ) : null;

  // Warnings never reach the "attention" hero (only failures do), so show them on their own
  // in every other state. Without this a warning-only issue (like a missing tray icon) is invisible.
  const warnings =
    status && state !== "attention" && state !== "loading"
      ? findIssues(status, go)
          .filter((i) => i.severity === "warn" && i.standalone)
          .map((i) => (
            <div
              key={i.title}
              role="region"
              aria-label={i.title}
              className={cn(heroBox, "flex flex-wrap items-start gap-x-3 gap-y-1 border-amber-line bg-amber-bg")}
            >
              <TriangleAlert className="mt-0.5 size-4 shrink-0 text-amber" aria-hidden />
              <div className="min-w-0 flex-1">
                <p className="font-medium">{i.title}</p>
                <p className="text-xs text-muted-foreground">{i.detail}</p>
              </div>
              {i.action && (
                <Button size="sm" variant="outline" onClick={i.action.run}>
                  {i.action.label}
                </Button>
              )}
            </div>
          ))
      : null;

  let hero: React.ReactNode;

  if (state === "loading" || !status) {
    hero = (
      <div className={cn(heroBox, "h-28 border-separator bg-group")} aria-busy="true">
        <span className="sr-only">Checking status…</span>
      </div>
    );
  } else if (state === "attention") {
    const issues = findIssues({ ...status, provider }, go);
    hero = (
      <div
        role="region"
        aria-label="Status"
        className={cn(heroBox, "border-fail/40 bg-[color-mix(in_srgb,var(--fail)_8%,var(--group-bg))]")}
      >
        <div className="flex items-center gap-2 text-[15px] font-semibold">
          <OctagonAlert className="size-5 text-fail" aria-hidden />
          {issues.some((i) => i.title === WAYLAND_TITLE)
            ? "Sparkpen can't work on this desktop yet"
            : issues.length > 1
              ? `${issues.length} things to fix before the hotkey works`
              : "One thing to fix before the hotkey works"}
        </div>
        <ul className="mt-2.5 grid gap-2.5">
          {issues.map((i) => (
            <li key={i.title} className="flex flex-wrap items-start gap-x-3 gap-y-1">
              <TriangleAlert
                className={cn("mt-0.5 size-4 shrink-0", i.severity === "fail" ? "text-fail" : "text-amber")}
                aria-hidden
              />
              <div className="min-w-0 flex-1">
                <p className="font-medium">{i.title}</p>
                <p className="text-xs text-muted-foreground">{i.detail}</p>
              </div>
              {i.action && (
                <Button size="sm" variant="outline" onClick={i.action.run}>
                  {i.action.label}
                </Button>
              )}
            </li>
          ))}
        </ul>
        <p className="mt-2.5 text-xs text-muted-foreground">You can still try fixes below.</p>
      </div>
    );
  } else {
    const lf = status.last_fix;
    hero = (
      <div role="region" aria-label="Status" className={cn(heroBox, "border-separator bg-group")}>
        <div
          className="pointer-events-none absolute -right-10 -top-12 h-36 w-52 rounded-full opacity-70"
          style={{ background: "radial-gradient(closest-side, var(--glow-1), transparent)" }}
          aria-hidden
        />
        <div className="relative grid gap-1">
          <div className="flex items-center gap-2 text-[15px] font-semibold">
            <CircleCheck className="size-4 text-ok" aria-hidden />
            Ready
          </div>
          <p className="flex flex-wrap items-center gap-1.5 text-muted-foreground">
            Select text in any app and press <HotkeyKbd hotkey={status.hotkey} />
          </p>
          <p className="text-xs text-muted-foreground">
            {providerName(status.provider)}
            {" · "}
            <span className="font-mono">{status.model}</span> · your key
          </p>
          <p className="text-xs text-muted-foreground">
            {lf
              ? `Last fix ${ago(lf.at_ms, now)} · ${lf.status === "ok" ? `${(lf.elapsed_ms / 1000).toFixed(1)} s · ${lf.chars} chars` : lf.head}`
              : "No fixes yet — try one below"}
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="grid gap-3" aria-live="polite">
      {notice}
      {warnings}
      {hero}
    </div>
  );
}
