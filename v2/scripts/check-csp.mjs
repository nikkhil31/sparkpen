// Release CSP check: serve the production frontend build (`dist/`) with the PRODUCTION
// content-security-policy from tauri.conf.json, load every page in a real browser, and fail on
// any CSP violation or uncaught error.
//
// The native webview cannot be driven from CI, so this is the closest stand-in: same assets,
// same policy string. `devCsp` is intentionally not used (it allows eval and the dev server).
//
//   npm run build && npm run check:csp
import { createServer } from "node:http";
import { readFile } from "node:fs/promises";
import { existsSync } from "node:fs";
import { extname, join, normalize } from "node:path";
import { chromium } from "@playwright/test";

const root = new URL("..", import.meta.url).pathname;
const dist = join(root, "dist");
if (!existsSync(join(dist, "index.html"))) {
  console.error("dist/ is missing: run `npm run build` first");
  process.exit(2);
}
const conf = JSON.parse(await readFile(join(root, "src-tauri/tauri.conf.json"), "utf8"));
const csp = conf.app?.security?.csp;
if (typeof csp !== "string" || !csp.includes("default-src")) {
  console.error("tauri.conf.json has no production csp");
  process.exit(1);
}

const types = {
  ".html": "text/html",
  ".js": "text/javascript",
  ".css": "text/css",
  ".svg": "image/svg+xml",
  ".woff2": "font/woff2",
  ".woff": "font/woff",
  ".png": "image/png",
};
const server = createServer(async (req, res) => {
  const path = normalize(decodeURIComponent(new URL(req.url, "http://x").pathname)).replace(/^(\.\.[/\\])+/, "");
  const file = path === "/" ? "/index.html" : path;
  try {
    const body = await readFile(join(dist, file));
    res.writeHead(200, {
      "content-type": types[extname(file)] ?? "application/octet-stream",
      "content-security-policy": csp,
    });
    res.end(body);
  } catch {
    res.writeHead(404).end();
  }
});
await new Promise((r) => server.listen(0, "127.0.0.1", r));
const base = `http://127.0.0.1:${server.address().port}`;

// Pages and whether uncaught errors also fail them. The pill talks to Tauri on a timer, which
// cannot work outside the app, so only its CSP behaviour is checked.
const pages = [
  { url: "/?mock=nokey", strict: true },
  { url: "/", strict: true },
  { url: "/pill.html?status=ok&label=fixed&hint=Cmd%2BV+to+undo", strict: false },
  { url: "/pill.html?waiting=1", strict: false },
];

const browser = await chromium.launch();
const problems = [];
for (const p of pages) {
  const page = await browser.newPage();
  const seen = [];
  await page.addInitScript(() => {
    window.__csp = [];
    document.addEventListener("securitypolicyviolation", (e) =>
      window.__csp.push(`${e.violatedDirective} blocked ${e.blockedURI || "inline"}`),
    );
  });
  page.on("console", (m) => {
    if (/content security policy/i.test(m.text())) seen.push(m.text());
    else if (p.strict && m.type() === "error") seen.push(`console.error: ${m.text()}`);
  });
  if (p.strict) page.on("pageerror", (e) => seen.push(`pageerror: ${e.message}`));
  await page.goto(base + p.url);
  await page.waitForLoadState("networkidle");
  if (p.url === "/") {
    // Touch every tab so lazily loaded code and styles are exercised too.
    try {
      for (const tab of ["AI", "General", "Home"]) {
        await page.getByRole("tab", { name: tab }).click({ timeout: 3000 });
      }
    } catch {
      seen.push("the settings UI did not render (blocked script?)");
    }
  }
  await page.waitForTimeout(500);
  seen.push(...(await page.evaluate(() => window.__csp)));
  if (seen.length) problems.push(`${p.url}\n  ${[...new Set(seen)].join("\n  ")}`);
  await page.close();
}
await browser.close();
server.close();

if (problems.length) {
  console.error(`CSP check FAILED\npolicy: ${csp}\n\n${problems.join("\n\n")}`);
  process.exit(1);
}
console.log(`CSP check passed: ${pages.length} pages, no violations under the production policy`);
