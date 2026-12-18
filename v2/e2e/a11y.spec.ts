import AxeBuilder from "@axe-core/playwright";
import { expect, test } from "@playwright/test";

// Automated accessibility scan (WCAG 2 A/AA, includes colour contrast) of every tab in both
// system themes. Fails on serious or critical violations only.

const VIEWS: { name: string; mock: string; tab: string }[] = [
  { name: "home", mock: "", tab: "Home" },
  { name: "home-nokey", mock: "nokey", tab: "Home" },
  { name: "ai", mock: "", tab: "AI" },
  { name: "general", mock: "", tab: "General" },
];

for (const scheme of ["light", "dark"] as const) {
  for (const v of VIEWS) {
    test(`a11y: ${v.name} (${scheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.goto(v.mock ? `/?mock=${v.mock}` : "/");
      await page.getByRole("tab", { name: v.tab }).click();
      await page.waitForTimeout(400); // the panel fades in
      const { violations } = await new AxeBuilder({ page }).withTags(["wcag2a", "wcag2aa", "wcag21aa"]).analyze();
      const bad = violations.filter((x) => x.impact === "serious" || x.impact === "critical");
      expect(
        bad.map((x) => `${x.id}: ${x.nodes.map((n) => n.target.join(" ")).join(" | ")}`),
        "serious or critical accessibility violations",
      ).toEqual([]);
    });
  }
}

// prefers-reduced-motion: nothing may loop forever, and nothing may animate for long.
for (const v of VIEWS) {
  test(`reduced motion: no looping animation (${v.name})`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    await page.goto(v.mock ? `/?mock=${v.mock}` : "/");
    await page.getByRole("tab", { name: v.tab }).click();
    await page.waitForTimeout(400);
    const looping = await page.evaluate(() =>
      document
        .getAnimations()
        .filter((a) => a.effect?.getTiming().iterations === Infinity)
        .map((a) => a.id || (a.effect as KeyframeEffect).target?.className || "animation"),
    );
    expect(looping).toEqual([]);
  });
}

// While a fix is running the playground shimmers and glows in a loop, so it proves the check can fail.
const loopingCount = () => document.getAnimations().filter((a) => a.effect?.getTiming().iterations === Infinity).length;

async function startFix(page: import("@playwright/test").Page) {
  await page.goto("/");
  await page.getByLabel("Insert a sample").selectOption({ label: "Typos" });
  await page.getByRole("button", { name: "Fix it" }).click();
  await page.waitForTimeout(300); // the mock fix takes ~2.5s: still working
}

test("control: a running fix loops without the preference", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "no-preference" });
  await startFix(page);
  expect(await page.evaluate(loopingCount)).toBeGreaterThan(0);
});

test("a running fix does not loop with prefers-reduced-motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await startFix(page);
  expect(await page.evaluate(loopingCount)).toBe(0);
});
