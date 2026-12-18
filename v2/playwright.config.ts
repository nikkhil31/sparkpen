import { defineConfig, devices } from "@playwright/test";

// UI tests run the real React app in a plain browser: `src/lib/api.ts` answers from its in-memory
// mock when Tauri is absent, and `?mock=<mode>` forces a state. The native parts (hotkey, paste,
// tray) cannot be driven from CI; see TESTING.md.
export default defineConfig({
  testDir: "e2e",
  // Screenshot baselines are per platform (font rendering); see e2e/visual.spec.ts.
  snapshotPathTemplate: "{testDir}/__screenshots__/{projectName}-{platform}/{arg}{ext}",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.CI ? [["github"], ["html", { open: "never" }]] : "list",
  use: {
    baseURL: "http://localhost:1420",
    trace: "retain-on-failure",
  },
  // The settings window is portrait and 440 wide.
  projects: [{ name: "chromium", use: { ...devices["Desktop Chrome"], viewport: { width: 440, height: 720 } } }],
  webServer: {
    command: "npm run dev",
    url: "http://localhost:1420",
    reuseExistingServer: !process.env.CI,
    timeout: 60_000,
  },
});
