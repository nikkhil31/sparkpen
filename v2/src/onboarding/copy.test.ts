import { describe, expect, it } from "vitest";
import { COPY, staleHint, trayCopy } from "./copy";

describe("platform wording", () => {
  it("says menu bar on macOS and system tray on Linux", () => {
    expect(trayCopy("macos").title).toMatch(/menu bar/);
    expect(trayCopy(undefined).title).toMatch(/menu bar/);
    expect(trayCopy("linux").title).toMatch(/system tray/);
    expect(trayCopy("linux").hint).toMatch(/applications menu/);
  });
  it("points Windows users at the tray behind the arrow", () => {
    expect(trayCopy("windows").title).toMatch(/tray/);
    expect(trayCopy("windows").hint).toMatch(/\^ arrow/);
  });
  it("the hotkey copy names no single operating system", () => {
    expect(COPY.hotkey.free).not.toMatch(/macOS/);
  });
});

describe("staleHint", () => {
  it("names the app macOS lists and says how to re-add it", () => {
    const t = staleHint("Terminal");
    expect(t).toContain("select Terminal");
    expect(t).toMatch(/minus/);
    expect(t).toMatch(/plus/);
  });
});
