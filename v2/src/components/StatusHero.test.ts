import { describe, expect, it } from "vitest";
import { findIssues, heroState } from "@/components/StatusHero";
import type { AppStatus } from "@/lib/api";

const status = (over: Partial<AppStatus> = {}): AppStatus => ({
  hotkey: "super+shift+g",
  hotkey_registered: true,
  provider: "anthropic",
  model: "claude-haiku",
  provider_checks: [
    { provider: "anthropic", ready: true, detail: "key saved" },
    { provider: "openai", ready: false, detail: "no key" },
    { provider: "gemini", ready: false, detail: "no key" },
    { provider: "open-router", ready: false, detail: "no key" },
  ],
  accessibility: "ok",
  needs_restart: false,
  input_error: null,
  wayland: false,
  tray_ok: true,
  last_fix: null,
  style_preview: "",
  notice: null,
  onboarded: true,
  ...over,
});
const go = () => {};

describe("heroState", () => {
  it("is ready when the chosen provider has a key", () => {
    expect(heroState(status(), go)).toBe("ready");
  });
  it("asks for a key when the chosen provider has none", () => {
    expect(heroState(status(), go, "openai")).toBe("attention");
  });
  it("puts a missing Accessibility permission first", () => {
    expect(heroState(status({ accessibility: "missing" }), go)).toBe("attention");
  });
  it("is loading before status arrives", () => {
    expect(heroState(null, go)).toBe("loading");
  });
});

describe("findIssues without a tray icon", () => {
  const find = (o: Partial<AppStatus>) =>
    findIssues(status({ tray_ok: false, ...o }), () => {}).find((i) => i.title === "No tray icon");
  it("on Linux warns and links to the guide", () => {
    const issue = find({ accessibility: "not-applicable" });
    expect(issue?.severity).toBe("warn");
    expect(issue?.standalone).toBe(true);
    expect(issue?.detail).toContain("tray icon");
    expect(issue?.action?.label).toBe("Read the guide");
  });
  it("on Mac mentions the menu bar and has no Linux guide action", () => {
    const issue = find({ accessibility: "ok" });
    expect(issue?.detail).toContain("menu-bar icon");
    expect(issue?.action).toBeUndefined();
  });
  it("is quiet when the tray works", () => {
    const titles = findIssues(status(), () => {}).map((i) => i.title);
    expect(titles).not.toContain("No tray icon");
  });
  it("only standalone warnings are shown outside the attention hero", () => {
    const issues = findIssues(
      status({
        tray_ok: false,
        last_fix: { status: "fail", head: "boom", hint: "", at_ms: 0, elapsed_ms: 0, chars: 0 },
      }),
      () => {},
    );
    const standalone = issues.filter((i) => i.severity === "warn" && i.standalone).map((i) => i.title);
    expect(standalone).toEqual(["No tray icon"]);
  });
});

describe("findIssues on Wayland", () => {
  it("shows one clear Wayland issue instead of the generic copy-and-paste one", () => {
    const issues = findIssues(
      status({ wayland: true, input_error: "This desktop uses Wayland, which does not let Sparkpen copy" }),
      () => {},
    );
    const titles = issues.map((i) => i.title);
    expect(titles).toContain("This desktop is not supported yet");
    expect(titles).not.toContain("Copy and paste can't run");
    expect(issues.find((i) => i.title.startsWith("This desktop"))?.action?.label).toBe("Read the Linux guide");
  });
  it("keeps the generic issue for other input problems", () => {
    const titles = findIssues(status({ input_error: "xdotool is not installed" }), () => {}).map((i) => i.title);
    expect(titles).toContain("Copy and paste can't run");
  });
});
