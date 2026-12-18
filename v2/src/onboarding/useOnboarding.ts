import { useCallback, useEffect, useMemo, useState } from "react";
import { api, type AppStatus } from "@/lib/api";
import { nextStep, prevStep, progress, resumeStep, stepsFor, type StepId } from "./steps";

/**
 * The welcome flow's controller. Progress is saved on every step change (so a quit, or the
 * restart the permission step may ask for, resumes where the user was), and `done` covers both
 * finishing and skipping.
 */
export function useOnboarding(accessibility: AppStatus["accessibility"] | undefined) {
  // `null` until the saved state arrives, so a finished user never sees a flash of the welcome.
  const [saved, setSaved] = useState<{ step: string; done: boolean } | null>(null);
  const [current, setCurrent] = useState<StepId | null>(null);

  const load = useCallback(() => {
    api
      .getOnboarding()
      .then((o) => {
        setSaved(o);
        setCurrent(null);
      })
      // If the saved state cannot be read, do not trap the user in a flow: treat it as done.
      .catch(() => setSaved({ step: "", done: true }));
  }, []);
  useEffect(load, [load]);

  const steps = useMemo(() => stepsFor(accessibility), [accessibility]);
  const step: StepId | null = saved
    ? current && steps.includes(current)
      ? current
      : resumeStep(saved.step, steps)
    : null;

  const goTo = useCallback((s: StepId) => {
    setCurrent(s);
    api.setOnboarding(s, false).catch(() => {});
  }, []);

  const next = useCallback(() => {
    if (!step) return;
    const n = nextStep(steps, step);
    if (n) goTo(n);
  }, [step, steps, goTo]);

  const back = useCallback(() => {
    if (!step) return;
    const p = prevStep(steps, step);
    if (p) goTo(p);
  }, [step, steps, goTo]);

  /** Finish or skip: both end the flow. What is still missing stays on Home's status hero. */
  const finish = useCallback(() => {
    setSaved((s) => ({ step: s?.step ?? "", done: true }));
    api.setOnboarding(step ?? "finish", true).catch(() => {});
  }, [step]);

  /** "Show welcome again" in General. */
  const restart = useCallback(() => {
    api
      .resetOnboarding()
      .then(load)
      .catch(() => {});
  }, [load]);

  return {
    /** Still loading the saved state. */
    loading: saved === null,
    active: saved !== null && !saved.done,
    step,
    steps,
    position: step ? progress(steps, step) : { index: 0, total: steps.length },
    next,
    back,
    goTo,
    finish,
    restart,
  };
}

export type OnboardingCtl = ReturnType<typeof useOnboarding>;
