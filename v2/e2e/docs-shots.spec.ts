import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test, type Page } from "@playwright/test";

// Regenerates welcome-flow screenshots (written to e2e/docs-shots/). Not a test: it is
// skipped unless DOCS_SHOTS=1.   DOCS_SHOTS=1 npx playwright test e2e/docs-shots.spec.ts
test.skip(!process.env.DOCS_SHOTS, "set DOCS_SHOTS=1 to regenerate the docs screenshots");

test.use({ viewport: { width: 440, height: 720 }, colorScheme: "light", deviceScaleFactor: 1.5 });

const OUT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "docs-shots");

async function shot(page: Page, heading: string, step: string) {
  await expect(page.getByRole("heading", { name: heading })).toBeVisible();
  await page.screenshot({ path: path.join(OUT, `onboarding-${step}.png`), animations: "disabled" });
}

test("welcome flow screenshots", async ({ page }) => {
  await page.goto("/?mock=packaged");

  await shot(page, "Fix your writing, anywhere.", "welcome");
  await page.getByRole("button", { name: "Get started" }).click();

  // The packaged mock starts with no key, so the button reads "Skip for now".
  await shot(page, "Add your API key", "provider");
  await page.getByRole("button", { name: "Skip for now" }).click();

  await shot(page, "Allow Accessibility access", "permission");
  // The mock grants Accessibility when the button is pressed, then asks for a restart.
  await page.getByRole("button", { name: "Open System Settings" }).click();
  await page.getByRole("button", { name: /Restart Sparkpen/ }).click();
  await page.getByRole("button", { name: "Continue" }).click();

  await shot(page, "Choose your hotkey", "hotkey");
  await page.getByRole("button", { name: "Continue" }).click();

  await shot(page, "Try it for real", "try");
  await page.getByRole("button", { name: "Skip this step" }).click();

  await shot(page, "You are all set.", "finish");
});
