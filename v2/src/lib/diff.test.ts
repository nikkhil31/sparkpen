import { describe, expect, it } from "vitest";
import { diffWords, finalText } from "./diff";

describe("diffWords", () => {
  it("reports no changes for identical text", () => {
    const r = diffWords("same text.", "same text.");
    expect(r.changes).toBe(0);
    expect(r.segs).toEqual([{ op: "eq", text: "same text." }]);
  });

  it("marks only the swapped word, not its punctuation", () => {
    const r = diffWords("go tomorow, ok", "go tomorrow, ok");
    expect(r.changes).toBe(1);
    expect(r.segs.filter((s) => s.op === "del")).toEqual([{ op: "del", text: "tomorow" }]);
    expect(r.segs.filter((s) => s.op === "ins")).toEqual([{ op: "ins", text: "tomorrow" }]);
  });

  it("detects punctuation-only changes", () => {
    const r = diffWords("hello world", "hello, world");
    expect(r.changes).toBe(1);
    expect(finalText(r)).toBe("hello, world");
  });

  it("treats adjacent replaced words as one change, separated ones as two", () => {
    const adjacent = diffWords("go to the libary now", "go to the public library now");
    expect(finalText(adjacent)).toBe("go to the public library now");
    expect(adjacent.changes).toBe(1);

    const apart = diffWords("me and him went", "he and I went");
    expect(finalText(apart)).toBe("he and I went");
    expect(apart.changes).toBe(2); // "and" is unchanged between them
  });

  it("round-trips: final text equals the corrected text", () => {
    const before = "their going to the libary tomorow, me and him.";
    const after = "They're going to the library tomorrow, he and I.";
    expect(finalText(diffWords(before, after))).toBe(after);
  });

  it("handles emoji, CJK and accents", () => {
    for (const [a, b] of [
      ["café 😀 ok", "cafe 😀 ok"],
      ["你好 世界", "你好 世界!"],
      ["naive", "naïve"],
    ]) {
      expect(finalText(diffWords(a, b))).toBe(b);
    }
  });

  it("counts whitespace-only changes", () => {
    const r = diffWords("a  b", "a b");
    expect(r.changes).toBe(1);
    expect(finalText(r)).toBe("a b");
  });

  it("handles a full rewrite", () => {
    const r = diffWords("alpha beta", "gamma delta");
    expect(r.changes).toBe(1);
    expect(finalText(r)).toBe("gamma delta");
  });

  it("stays fast on a 2000 character input", () => {
    const a = Array.from({ length: 330 }, (_, i) => `word${i}`)
      .join(" ")
      .slice(0, 2000);
    const b = a.replace(/word1(\d)/g, "WORD$1");
    const t = performance.now();
    diffWords(a, b);
    expect(performance.now() - t).toBeLessThan(50);
  });
});
