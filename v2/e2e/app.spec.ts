import { expect, test, type Page } from "@playwright/test";

// The settings UI in a plain browser: `api.ts` answers from its mock, `?mock=` picks the state.

const TABS = ["Home", "AI", "General"] as const;

async function open(page: Page, mock = "", tab?: (typeof TABS)[number]) {
  await page.goto(mock ? `/?mock=${mock}` : "/");
  await expect(page.getByRole("tablist", { name: "Settings sections" })).toBeVisible();
  if (tab) await page.getByRole("tab", { name: tab }).click();
}

// A CSP or runtime error would show up here first.
test.beforeEach(({ page }) => {
  page.on("pageerror", (e) => {
    throw e;
  });
});

test.describe("tabs", () => {
  const marker: Record<(typeof TABS)[number], string> = {
    Home: "Try it",
    AI: "Fixes are made with your own API key.",
    General: "Longest selection",
  };

  for (const tab of TABS) {
    test(`${tab} tab renders`, async ({ page }) => {
      await open(page, "", tab);
      await expect(page.getByRole("tab", { name: tab })).toHaveAttribute("aria-selected", "true");
      await expect(page.getByRole("tabpanel")).toContainText(marker[tab]);
    });
  }

  test("arrow keys move between tabs", async ({ page }) => {
    await open(page, "", "Home");
    await page.getByRole("tab", { name: "Home" }).press("ArrowRight");
    await expect(page.getByRole("tab", { name: "AI" })).toHaveAttribute("aria-selected", "true");
    await page.getByRole("tab", { name: "AI" }).press("End");
    await expect(page.getByRole("tab", { name: "General" })).toHaveAttribute("aria-selected", "true");
  });
});

test.describe("no API key", () => {
  test("Home asks for one and leads to the AI tab", async ({ page }) => {
    await open(page, "nokey", "Home");
    const panel = page.getByRole("tabpanel");
    await expect(panel.getByText("Anthropic has no key")).toBeVisible();
    await panel.getByRole("button", { name: "Add a key" }).click();
    await expect(page.getByRole("tab", { name: "AI" })).toHaveAttribute("aria-selected", "true");
  });
});

test.describe("AI tab", () => {
  test("lists the providers and switching shows that provider's key field", async ({ page }) => {
    await open(page, "", "AI");
    const providers = page.getByRole("radiogroup", { name: "Provider" });
    for (const name of ["Anthropic", "OpenAI", "Gemini", "OpenRouter"]) {
      await expect(providers.getByRole("radio", { name: new RegExp(name) })).toBeVisible();
    }
    await expect(providers.getByRole("radio", { name: /Anthropic/ })).toBeChecked();
    await providers.getByRole("radio", { name: /OpenAI/ }).click();
    await expect(page.getByLabel("OpenAI API key")).toBeVisible();
  });
});

test.describe("playground", () => {
  test("a sample is fixed and the diff can be toggled", async ({ page }) => {
    await open(page, "", "Home");
    await page.getByLabel("Insert a sample").selectOption({ label: "Typos" });
    const input = page.getByLabel("Your text");
    await expect(input).toHaveValue(/libary/);

    await page.getByRole("button", { name: "Fix it" }).click();
    const panel = page.getByRole("tabpanel");
    await expect(panel.getByRole("group", { name: "Result view" })).toBeVisible({ timeout: 10_000 });
    await expect(panel.getByText(/\d+ changes?/).first()).toBeVisible();

    // Changes view marks edits; Final view shows the clean text.
    await expect(panel.getByRole("button", { name: "Changes" })).toHaveAttribute("aria-pressed", "true");
    await panel.getByRole("button", { name: "Final" }).click();
    await expect(panel.getByText("They're going to the library tomorrow, he and I.")).toBeVisible();
  });

  test("clean text reports nothing to change", async ({ page }) => {
    await open(page, "", "Home");
    await page.getByLabel("Your text").fill("This sentence is already fine.");
    await page.getByRole("button", { name: "Fix it" }).click();
    await expect(page.getByText("Already correct, nothing to change.")).toBeVisible({ timeout: 10_000 });
  });

  test("Cmd/Ctrl+Enter fixes", async ({ page }) => {
    await open(page, "", "Home");
    await page.getByLabel("Your text").fill("teh cat");
    await page.getByLabel("Your text").press("ControlOrMeta+Enter");
    await expect(page.getByRole("group", { name: "Result view" })).toBeVisible({ timeout: 10_000 });
  });
});

test.describe("theme", () => {
  // Pixel baselines live in visual.spec.ts; this checks the theme switch itself on every OS.
  for (const scheme of ["light", "dark"] as const) {
    test(`${scheme} mode paints a ${scheme} page`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme });
      await open(page, "", "Home");
      const luminance = await page.evaluate(() => {
        const [r, g, b] = getComputedStyle(document.body)
          .backgroundColor.match(/\d+(\.\d+)?/g)!
          .map(Number);
        const bg = getComputedStyle(document.documentElement).backgroundColor;
        return { body: (r + g + b) / 3, alpha: /rgba\(.*,\s*0\)/.test(bg) };
      });
      // Body may be transparent over a themed root; fall back to the root element then.
      const root = await page.evaluate(() => {
        const [r, g, b] = getComputedStyle(document.documentElement)
          .backgroundColor.match(/\d+(\.\d+)?/g)!
          .map(Number);
        return (r + g + b) / 3;
      });
      const value = luminance.alpha ? root : luminance.body;
      if (scheme === "dark") expect(value).toBeLessThan(110);
      else expect(value).toBeGreaterThan(140);
    });
  }
});

test.describe("manual update check (Linux)", () => {
  test("a newer version shows a Download button and the guide link", async ({ page }) => {
    await open(page, "linuxupdate", "General");
    await page.getByRole("button", { name: "Check for updates" }).click();
    await expect(page.getByRole("button", { name: "Download" })).toBeVisible();
    await expect(page.getByText("Version 9.9.9 is available.")).toBeVisible();
    await expect(page.getByRole("button", { name: "Ubuntu guide" })).toBeVisible();
  });

  test("up to date says so and keeps the Check button", async ({ page }) => {
    await open(page, "linuxuptodate", "General");
    await page.getByRole("button", { name: "Check for updates" }).click();
    await expect(page.getByText("You're up to date (version 0.2.3).")).toBeVisible();
    await expect(page.getByRole("button", { name: "Download" })).toHaveCount(0);
  });
});

test.describe("crash and problem reporting", () => {
  test("Report a problem shows what is attached and lets you remove a line", async ({ page }) => {
    await open(page, "", "General");
    await page.getByRole("button", { name: "Report a problem" }).click();
    const panel = page.getByTestId("report-panel");
    await expect(panel).toContainText("App version:");
    await expect(panel).toContainText(/never attaches your text, API\s+keys or log files/);
    await expect(panel.getByRole("button", { name: "Open GitHub issue" })).toBeEnabled();
    await panel.getByRole("checkbox").first().uncheck();
    await expect(panel.getByRole("button", { name: "Email support" })).toBeEnabled();
    await panel.getByRole("button", { name: "Close" }).click();
    await expect(page.getByTestId("report-panel")).toHaveCount(0);
  });

  test("after a crash the user can review the report, which includes it", async ({ page }) => {
    await open(page, "crashprompt", "General");
    await expect(page.getByRole("alert")).toContainText("ran into a problem");
    await page.getByRole("button", { name: "Review report" }).click();
    await expect(page.getByRole("alert")).toHaveCount(0);
    const panel = page.getByTestId("report-panel");
    await expect(panel.getByLabel("Last crash report")).toBeChecked();
    await expect(panel.getByLabel("Crash report contents")).toContainText("src/flow.rs:10");
    await expect(panel).toBeInViewport();
  });

  test("dismissing the crash prompt deletes the report", async ({ page }) => {
    await open(page, "crashprompt", "General");
    await page.getByRole("button", { name: "Dismiss" }).click();
    await expect(page.getByRole("alert")).toHaveCount(0);
    await page.getByRole("button", { name: "Report a problem" }).click();
    await expect(page.getByTestId("report-panel")).toContainText("App version:");
    await expect(page.getByLabel("Last crash report")).toHaveCount(0);
  });
});

test.describe("No tray icon", () => {
  test("Home explains the missing menu-bar icon (Mac copy)", async ({ page }) => {
    await open(page, "notray", "Home");
    await expect(page.getByText("No tray icon")).toBeVisible();
    await expect(page.getByText(/menu-bar icon/)).toBeVisible();
    await expect(page.getByRole("button", { name: "Read the guide" })).toHaveCount(0);
  });
  test("shows once in the attention hero", async ({ page }) => {
    await open(page, "notray-attention", "Home");
    await expect(page.getByText("No tray icon")).toHaveCount(1);
  });
});

test.describe("Failed fix", () => {
  test("the ready hero shows the failed head only once", async ({ page }) => {
    await open(page, "fail", "Home");
    await expect(page.getByText("OpenAI rejected the key")).toHaveCount(1);
  });
});

test.describe("Wayland", () => {
  test("Home says the desktop is not supported and links to the guide", async ({ page }) => {
    await open(page, "wayland", "Home");
    await expect(page.getByText("This desktop is not supported yet")).toBeVisible();
    await expect(page.getByText("Sparkpen can't work on this desktop yet")).toBeVisible();
    await expect(page.getByRole("button", { name: "Read the Linux guide" })).toBeVisible();
  });
});
