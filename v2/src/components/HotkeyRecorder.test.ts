import { describe, expect, it } from "vitest";
import { decideKey, hotkeyAdvice, keyName } from "./HotkeyRecorder";

describe("keyName", () => {
  it("reads letters from the physical key, not the typed symbol", () => {
    // macOS with Option held: Option+G types "©", but the key is still G.
    expect(keyName({ key: "©", code: "KeyG" })).toBe("g");
    expect(keyName({ key: "G", code: "KeyG" })).toBe("g");
  });
  it("reads digits the same way", () => {
    expect(keyName({ key: "¡", code: "Digit1" })).toBe("1");
  });
  it("falls back to the key name for everything else", () => {
    expect(keyName({ key: "F5", code: "F5" })).toBe("f5");
    expect(keyName({ key: " ", code: "Space" })).toBe(" ");
  });
});

describe("decideKey", () => {
  const k = (
    key: string,
    mods: Partial<Record<"metaKey" | "ctrlKey" | "altKey" | "shiftKey", boolean>> = {},
    code = "",
  ) => ({
    key,
    code,
    metaKey: false,
    ctrlKey: false,
    altKey: false,
    shiftKey: false,
    ...mods,
  });
  it("Esc cancels", () => expect(decideKey(k("Escape"))).toEqual({ kind: "cancel" }));
  it("Tab and Shift+Tab pass through so focus is never trapped", () => {
    expect(decideKey(k("Tab"))).toEqual({ kind: "pass" });
    expect(decideKey(k("Tab", { shiftKey: true }))).toEqual({ kind: "pass" });
  });
  it("waits on modifier-only presses", () =>
    expect(decideKey(k("Shift", { shiftKey: true }))).toEqual({ kind: "wait" }));
  it("rejects a bare key", () => expect(decideKey(k("g", {}, "KeyG")).kind).toBe("error"));
  it("commits a combo", () => {
    expect(decideKey(k("©", { ctrlKey: true, altKey: true, shiftKey: true }, "KeyG"))).toEqual({
      kind: "commit",
      hotkey: "ctrl+alt+shift+g",
    });
  });
});

describe("hotkeyAdvice", () => {
  it("warns about the Win key and bare Ctrl+Alt on Windows", () => {
    expect(hotkeyAdvice("super+g", "windows")).toMatch(/Win-key/);
    expect(hotkeyAdvice("ctrl+alt+g", "windows")).toMatch(/AltGr/);
  });
  it("is quiet for the default, other modifiers and other platforms", () => {
    expect(hotkeyAdvice("ctrl+alt+shift+g", "windows")).toBeNull();
    expect(hotkeyAdvice("ctrl+shift+g", "windows")).toBeNull();
    expect(hotkeyAdvice("super+g", "other")).toBeNull();
    expect(hotkeyAdvice("ctrl+alt+g", "other")).toBeNull();
  });
});
