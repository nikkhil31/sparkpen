import { describe, expect, it } from "vitest";
import { isOpenableLink } from "./api";

describe("isOpenableLink", () => {
  it("allows https pages and mailto drafts", () => {
    expect(isOpenableLink("https://sparkpen.app/privacy")).toBe(true);
    expect(isOpenableLink("mailto:hi@example.com?subject=a%20b")).toBe(true);
  });
  it("refuses everything else", () => {
    for (const u of [
      "http://example.com",
      "file:///etc/passwd",
      "tel:123",
      "javascript:alert(1)",
      "ssh://x",
      "nope",
      "",
    ])
      expect(isOpenableLink(u)).toBe(false);
  });
});
