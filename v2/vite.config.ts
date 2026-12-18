import { defineConfig } from "vitest/config";
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import path from "node:path";
import { readFileSync } from "node:fs";

// One version, shown in About: the Tauri bundle version.
const version: string = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8")).version ?? "0.0.0";

// Two entry points: the settings window (React) and the status pill overlay (vanilla — it is
// tiny, transparent and animation-only, and must not receive Tailwind's preflight).
export default defineConfig({
  plugins: [react(), tailwindcss()],
  define: { __APP_VERSION__: JSON.stringify(version) },
  resolve: { alias: { "@": path.resolve(__dirname, "src") } },
  // Playwright specs live in e2e/ and run with `npm run test:e2e`, not vitest.
  test: { exclude: ["e2e/**", "node_modules/**", "dist/**"] },
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: {
    rollupOptions: {
      input: {
        main: "index.html",
        pill: "pill.html",
      },
    },
  },
});
