import { describe, expect, it } from "vitest";
import { decideManual } from "./manualUpdate";

describe("decideManual", () => {
  it("offers the download when a newer version exists", () => {
    const d = decideManual({ latest: "0.3.0", current: "0.2.3", newer: true });
    expect(d).toEqual({ kind: "newer", version: "0.3.0", message: "Version 0.3.0 is available." });
  });
  it("says the user is up to date otherwise", () => {
    const d = decideManual({ latest: "0.2.3", current: "0.2.3", newer: false });
    expect(d).toEqual({ kind: "current", message: "You're up to date (version 0.2.3)." });
  });
});
