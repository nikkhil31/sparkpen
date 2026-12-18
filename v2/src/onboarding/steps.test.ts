import { describe, expect, it } from "vitest";
import {
  isFirstRealFix,
  nextStep,
  permissionReady,
  permissionView,
  prevStep,
  progress,
  resumeStep,
  showLauncherNotes,
  STEP_IDS,
  stepsFor,
} from "./steps";
import { knownClash } from "./copy";

describe("step order", () => {
  it("has all six steps on macOS", () => {
    expect(stepsFor("ok")).toEqual([...STEP_IDS]);
    expect(stepsFor("missing")).toHaveLength(6);
    expect(stepsFor(undefined)).toHaveLength(6);
  });
  it("drops the permission step where there is no permission (Linux)", () => {
    const s = stepsFor("not-applicable");
    expect(s).not.toContain("permission");
    expect(s).toHaveLength(5);
  });
  it("walks forward and back, and stops at the edges", () => {
    const s = stepsFor("ok");
    expect(nextStep(s, "welcome")).toBe("provider");
    expect(nextStep(s, "try")).toBe("finish");
    expect(nextStep(s, "finish")).toBeNull();
    expect(prevStep(s, "provider")).toBe("welcome");
    expect(prevStep(s, "welcome")).toBeNull();
  });
  it("skips the missing permission step in both directions on Linux", () => {
    const s = stepsFor("not-applicable");
    expect(nextStep(s, "provider")).toBe("hotkey");
    expect(prevStep(s, "hotkey")).toBe("provider");
  });
  it("counts progress over the steps that exist", () => {
    expect(progress(stepsFor("ok"), "hotkey")).toEqual({ index: 3, total: 6 });
    expect(progress(stepsFor("not-applicable"), "hotkey")).toEqual({ index: 2, total: 5 });
  });
});

describe("resume", () => {
  it("returns to the saved step", () => {
    for (const id of STEP_IDS) expect(resumeStep(id, stepsFor("ok"))).toBe(id);
  });
  it("starts over for an empty, unknown or inapplicable step", () => {
    expect(resumeStep("", stepsFor("ok"))).toBe("welcome");
    expect(resumeStep("nonsense", stepsFor("ok"))).toBe("welcome");
    expect(resumeStep("permission", stepsFor("not-applicable"))).toBe("welcome");
  });
});

describe("first real fix", () => {
  it("only a successful fix on the try step counts", () => {
    expect(isFirstRealFix("try", { status: "ok" })).toBe(true);
    expect(isFirstRealFix("try", { status: "warn" })).toBe(false);
    expect(isFirstRealFix("try", { status: "fail" })).toBe(false);
    expect(isFirstRealFix("try", null)).toBe(false);
  });
  it("a fix on another step is ignored", () => {
    expect(isFirstRealFix("hotkey", { status: "ok" })).toBe(false);
    expect(isFirstRealFix("finish", { status: "ok" })).toBe(false);
  });
});

describe("permission", () => {
  it("is missing, then needs a restart, then granted", () => {
    expect(permissionView({ accessibility: "missing", needs_restart: false })).toBe("missing");
    expect(permissionView({ accessibility: "ok", needs_restart: true })).toBe("restart");
    expect(permissionView({ accessibility: "ok", needs_restart: false })).toBe("granted");
  });
  it("only lets the flow continue once macOS applies it", () => {
    expect(permissionReady({ accessibility: "missing", needs_restart: false })).toBe(false);
    expect(permissionReady({ accessibility: "ok", needs_restart: true })).toBe(false);
    expect(permissionReady({ accessibility: "ok", needs_restart: false })).toBe(true);
    expect(permissionReady({ accessibility: "not-applicable", needs_restart: false })).toBe(true);
  });
});

describe("known hotkey clashes", () => {
  it("flags Finder's Go to Folder however it is spelled", () => {
    for (const h of ["super+shift+g", "shift+super+g", "cmd+shift+g", "Command + Shift + G"]) {
      expect(knownClash(h), h).toMatch(/Finder/);
    }
  });
  it("warns about the Win key on Windows, and not about Mac-only shortcuts", () => {
    expect(knownClash("super+g", "windows")).toMatch(/Xbox Game Bar/);
    expect(knownClash("cmd+shift+g", "windows")).toMatch(/Win-key/);
    expect(knownClash("ctrl+space", "windows")).toBeNull();
    expect(knownClash("alt+ctrl+delete", "windows")).toMatch(/reserved/);
    expect(knownClash("ctrl+alt+shift+g", "windows")).toBeNull();
  });
  it("does not flag the default", () => {
    expect(knownClash("ctrl+alt+shift+g")).toBeNull();
  });
  it("is safe on junk", () => {
    expect(knownClash("")).toBeNull();
    expect(knownClash("+")).toBeNull();
  });
});

describe("showLauncherNotes", () => {
  const st = (packaged: boolean) =>
    ({ accessibility: "missing", needs_restart: false, launcher: "Terminal", packaged }) as const;
  it("shows the notes only for developer runs", () => {
    expect(showLauncherNotes(st(false))).toBe(true);
    expect(showLauncherNotes(st(true))).toBe(false);
    expect(showLauncherNotes(null)).toBe(false);
  });
});
