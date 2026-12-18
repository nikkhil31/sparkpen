import { describe, expect, it } from "vitest";
import { modifierNames } from "./Kbd";

describe("modifierNames", () => {
  it("uses symbols on a Mac", () => {
    expect(modifierNames("mac").super).toBe("⌘");
  });
  it("calls the Super key Win on Windows and Super elsewhere", () => {
    expect(modifierNames("windows").super).toBe("Win");
    expect(modifierNames("other").super).toBe("Super");
    expect(modifierNames("windows").ctrl).toBe("Ctrl");
  });
});
