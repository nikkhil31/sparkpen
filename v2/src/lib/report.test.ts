import { describe, expect, it } from "vitest";
import type { DiagField } from "./api";
import { detailsText, issueUrl, ISSUES_URL, mailtoUrl, reportText, SUPPORT_EMAIL, type Report } from "./report";

const fields: DiagField[] = [
  { key: "app_version", label: "App version", value: "0.3.0" },
  { key: "provider_kind", label: "Provider", value: "openai" },
  { key: "uptime_s", label: "Running for", value: "9s" },
];
const report = (over: Partial<Report> = {}): Report => ({
  fields,
  removed: new Set(),
  note: "",
  category: "other",
  crash: null,
  ...over,
});
const crash = JSON.stringify({
  kind: "crash",
  message: "byte index",
  location: "src/flow.rs:1",
  frames: Array.from({ length: 40 }, (_, i) => `sparkpen_lib::frame_${i} ${"x".repeat(150)}`),
});

describe("report", () => {
  it("leaves out fields the user removed", () => {
    const t = reportText(report({ removed: new Set(["provider_kind"]) }));
    expect(t).toContain("App version: 0.3.0");
    expect(t).not.toContain("Provider");
  });

  it("shows the user's own words and the category", () => {
    const t = reportText(report({ note: "nothing happens", category: "permission" }));
    expect(t).toContain("Problem: Accessibility permission");
    expect(t).toContain("nothing happens");
  });

  it("adds the crash only when one is attached", () => {
    expect(reportText(report())).not.toContain("Last crash");
    expect(reportText(report({ crash }))).toContain("message: byte index");
    expect(reportText(report({ crash: "not json" }))).not.toContain("Last crash");
  });

  it("builds a mailto to support with an encoded body", () => {
    const u = mailtoUrl(report({ note: "a & b" }));
    expect(u.startsWith(`mailto:${SUPPORT_EMAIL}?subject=`)).toBe(true);
    expect(u).toContain(encodeURIComponent("a & b"));
  });

  it("trims the note, never the details, when the link is too long", () => {
    const u = mailtoUrl(report({ note: "x".repeat(5000) }));
    expect(u.length).toBeLessThanOrEqual(1800);
    expect(decodeURIComponent(u)).toContain(detailsText(fields, new Set()));
  });

  it("never cuts an emoji in half while trimming", () => {
    for (const note of ["🙂".repeat(900), `a${"🙂".repeat(900)}`]) {
      expect(mailtoUrl(report({ note })).length).toBeLessThanOrEqual(1800);
    }
  });

  it("opens a prefilled issue, dropping the last crash frames before the user's words", () => {
    const u = issueUrl(report({ note: "it stopped", crash }));
    expect(u.startsWith(`${ISSUES_URL}?title=`)).toBe(true);
    expect(u.length).toBeLessThanOrEqual(6000);
    const body = decodeURIComponent(u);
    expect(body).toContain("it stopped");
    expect(body).toContain("frame_0");
    expect(body).not.toContain("frame_39");
  });
});
