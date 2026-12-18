// The welcome flow's step logic: pure functions, no React, so the order, resume and skip
// rules are unit-tested (steps.test.ts).

import type { AccessibilityStatus, AppStatus, LastFix } from "@/lib/api";

export const STEP_IDS = ["welcome", "provider", "permission", "hotkey", "try", "finish"] as const;
export type StepId = (typeof STEP_IDS)[number];

/** Steps that apply on this platform. Linux (X11) has no Accessibility permission to ask for. */
export function stepsFor(accessibility: AppStatus["accessibility"] | undefined): StepId[] {
  return accessibility === "not-applicable" ? STEP_IDS.filter((s) => s !== "permission") : [...STEP_IDS];
}

/** Where to resume. Anything unknown (empty, hand-edited, a step this platform skips) starts over. */
export function resumeStep(saved: string, steps: StepId[]): StepId {
  return steps.find((s) => s === saved) ?? steps[0];
}

export function nextStep(steps: StepId[], current: StepId): StepId | null {
  const i = steps.indexOf(current);
  return i >= 0 && i < steps.length - 1 ? steps[i + 1] : null;
}

export function prevStep(steps: StepId[], current: StepId): StepId | null {
  const i = steps.indexOf(current);
  return i > 0 ? steps[i - 1] : null;
}

/** "Step 3 of 6", counted over the steps that exist on this platform. */
export function progress(steps: StepId[], current: StepId): { index: number; total: number } {
  return { index: Math.max(0, steps.indexOf(current)), total: steps.length };
}

/**
 * Whether a `fix-finished` event is the first real fix the "Try it" step waits for. Only a
 * successful fix counts: a warning or a failure (too long, offline) is not a celebration.
 */
export function isFirstRealFix(step: StepId, fix: Pick<LastFix, "status"> | null): boolean {
  return step === "try" && fix?.status === "ok";
}

/** Permission is only "done" once macOS applies it: granted, and no restart is pending. */
export function permissionReady(a: { accessibility: AppStatus["accessibility"]; needs_restart: boolean }): boolean {
  return a.accessibility === "not-applicable" || (a.accessibility === "ok" && !a.needs_restart);
}

export type PermissionView = "missing" | "restart" | "granted";

export function permissionView(a: {
  accessibility: AppStatus["accessibility"];
  needs_restart: boolean;
}): PermissionView {
  if (a.accessibility === "missing") return "missing";
  return a.needs_restart ? "restart" : "granted";
}

/** Developer-run only: extra explanations about which app macOS asks you to allow. */
export function showLauncherNotes(a: AccessibilityStatus | null): boolean {
  return a ? !a.packaged : false;
}
