import { existsSync } from "node:fs";
import { expect, test } from "@playwright/test";

// Light/dark screenshot checks. Pixels differ per OS (font rendering), so baselines are per
// platform (`e2e/__screenshots__/chromium-<platform>/`) and a platform without committed
// baselines skips instead of failing. Create them on a platform with:
//   npm run test:e2e -- visual --update-snapshots

const hasBaselines = existsSync(`e2e/__screenshots__/chromium-${process.platform}`);
test.skip(!hasBaselines, `no screenshot baselines for ${process.platform}; see this file's header`);

const SHOTS: { name: string; mock: string; tab: string }[] = [
  { name: "home", mock: "", tab: "Home" },
  { name: "home-nokey", mock: "nokey", tab: "Home" },
  { name: "ai", mock: "", tab: "AI" },
  { name: "general", mock: "", tab: "General" },
];

for (const scheme of ["light", "dark"] as const) {
  for (const s of SHOTS) {
    test(`${s.name} (${scheme})`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.goto(s.mock ? `/?mock=${s.mock}` : "/");
      await page.getByRole("tab", { name: s.tab }).click();
      await page.waitForTimeout(400); // the panel fades in
      await expect(page).toHaveScreenshot(`${s.name}-${scheme}.png`, {
        maxDiffPixelRatio: 0.01,
        // Reset times and relative times differ run to run.
        mask: [page.getByText(/resets at|Resets|ago|in \d+ h/i)],
      });
    });
  }
}
