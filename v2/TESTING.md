# Testing Sparkpen v2

What runs where.

| Layer                       | Command (from `v2/`)                                                         | CI                 |
| --------------------------- | ---------------------------------------------------------------------------- | ------------------ |
| Rust unit tests             | `cd src-tauri && cargo test`                                                 | yes (Linux, macOS, Windows) |
| Rust lint                   | `cd src-tauri && cargo clippy --all-targets -- -D warnings`                  | yes                |
| Types, lint, format, vitest | `npm run check`                                                              | yes                |
| UI tests (Playwright)       | `npm run test:e2e`                                                           | yes                |
| Release scripts             | `scripts/release/release.test.sh`                                            | yes                |
| Release CSP check           | `npm run build && npm run check:csp`                                         | yes                |
| Provider contract suite     | `SPARKPEN_CONTRACT=1 ANTHROPIC_API_KEY=... cargo test contract -- --ignored` | never              |
| Real-app smoke              | `scripts/smoke.sh`                                                           | never              |
| Hotkey / paste / tray       | the checklist below                                                          | never              |

## UI tests

`e2e/*.spec.ts` run the real React app in a browser against the Vite dev server. Without Tauri,
`src/lib/api.ts` answers from an in-memory mock and `?mock=nokey|attention|fail|crashprompt|...`
forces a state. Install the browser once with `npx playwright install chromium`.

Screenshot checks (`e2e/visual.spec.ts`, light and dark) compare against baselines in
`e2e/__screenshots__/chromium-<platform>/`. Pixels differ per OS, so a platform without committed
baselines skips them. The committed baselines are macOS-only and are a local check: CI (Linux)
never compares them and relies on the theme assertions in `app.spec.ts`. They are kept because they
catch real layout regressions when you run the suite on a Mac; if they start to drift more than
they help, delete `e2e/__screenshots__` and the visual spec skips itself. After an
intentional UI change on macOS: `npm run test:e2e -- visual --update-snapshots`, then review the PNGs.

## Crash reporting (manual, macOS and Linux)

`SPARKPEN_TEST_CRASH=panic|event|frontend` makes a running dev build fail 3 s after launch
(`npm run tauri dev`). Reports are files in the `crashes` folder next to the log (macOS
`~/Library/Logs/sparkpen/crashes`, Linux `$XDG_STATE_HOME/sparkpen/crashes`). Nothing is uploaded.

1. `panic`: a `crash-*.json` appears; it has the version, `src/` locations and no text or paths.
2. `event`: an `event` report with `message: "test_event"`.
3. `frontend`: the settings window throws once (open it first) and the pill throws on its next
   show; each writes a `frontend` report. The pill hook rides on the URL, not `eval` (the
   production CSP forbids it).
4. After a real `panic` the next launch shows "Sparkpen ran into a problem" in General.
   Review report opens Report a problem with the crash ticked; Open GitHub issue shows it in the
   prefilled body. Dismiss deletes the files.
5. Killing the app (`kill -9`) leaves the `running` marker; the next launch records an
   `unclean_exit`. It never triggers the prompt.

Not covered yet: native crashes (abort, segfault) and macOS `.ips` parsing. A
panic inside a GTK/tao callback aborts after the hook has run, so the file is still written;
confirm this on Linux.

## Local CI

`scripts/ci-local.sh [frontend|rust|linux|release|all]` is a local stand-in for GitHub Actions (default: `frontend`). It mirrors the `frontend`, `rust` and `rust-macos` jobs, plus `release` (only in `all`). It does not run `npm ci` or `playwright install`. `rust` runs fmt, clippy and tests natively in `target/ci-local`, so your dev build cache stays valid; `linux` runs them in a `rust:1-bookworm` Docker container (Docker Desktop must be running; cargo output is kept in the `sparkpen-cargo-target` and `sparkpen-cargo-registry` volumes). On Apple silicon that container is arm64 (CI is x86_64). Free the volumes with `docker volume rm sparkpen-cargo-target sparkpen-cargo-registry`. The script prints a PASS/FAIL line per step and exits nonzero on any failure.

## Smoke test (macOS, local)

`scripts/smoke.sh` opens a TextEdit document with a typo, launches a built app with
`SPARKPEN_TEST_FIX=1`, and asserts the `✓ fixed` log line and the changed text. It needs
Accessibility permission for your terminal and uses your real settings and credentials.

## Manual checklist: what CI cannot drive

Run before a release, on a macOS build (`npm run tauri build -- --bundles app`) with the previous
copy quit. Tick each; note the app and macOS version.

Hotkey

- [ ] Ctrl+Option+Shift+G fixes a selection in Notes, TextEdit, a browser text field and a code editor.
- [ ] The key does nothing (and does not beep or crash) with no selection: pill says "nothing selected".
- [ ] Changing the hotkey in General works at once; the old combination stops working.
- [ ] With the settings window focused, the hotkey runs the playground instead of pasting into the window.

Copy / paste

- [ ] The fixed text replaces exactly the selection; surrounding text and leading/trailing spaces are kept.
- [ ] Cmd+V right after a fix pastes the ORIGINAL text (undo path); your earlier clipboard is not what comes back.
- [ ] Two fixes started a few seconds apart in different places both land, in order; the second pill says "waiting for earlier fix" while it queues.
- [ ] Click elsewhere while a fix is running: nothing is pasted, the pill says "selection moved", Cmd+V pastes the fix.
- [ ] Switch to another app while a fix is running: the fix still lands in the original app, or reports "target window is gone".
- [ ] Never: a fix pasted into the wrong place or over text that was not selected.

Tray and windows

- [ ] The tray icon shows; its menu opens Settings, and the window shows in front.
- [ ] No Dock icon; no window appears at launch (after the welcome flow has been done).
- [ ] The status pill appears top-right, never takes keyboard focus (typing continues in your app), and disappears by itself.
- [ ] Quit from the tray exits the app and releases the hotkey.
- [ ] macOS: with the app running and the window hidden, `open -a Sparkpen` (or double-clicking it in Applications) brings up the settings window.

Permissions and first run

- [ ] Without Accessibility permission the app says so; after granting and restarting, fixes work.
- [ ] A fresh profile shows the welcome flow (see `ONBOARDING-CHECKLIST.md`).

Windows (run on a real Windows 10/11 machine; none of this can be checked from macOS or Linux)

- [ ] `npm run tauri dev` starts; the tray icon shows (check the ^ overflow arrow) and its menu opens Settings.
- [ ] The default hotkey (Ctrl+Alt+Shift+G) fixes a selection in Notepad, Word, Chrome/Edge text fields and VS Code. Also try a non-US keyboard layout (AltGr layouts) and note any clash.
- [ ] Holding the hotkey for over a second does not type a stray "g" in the target, and no modifier is left stuck afterwards.
- [ ] The pill never takes focus (keep typing in the target while it shows) and never appears in the taskbar or Alt+Tab.
- [ ] Settings window: fixed 440px width looks right at 100%, 150% and 200% display scaling.
- [ ] A selection in an app running as administrator ends with "running as administrator", not silence or a wrong paste.
- [ ] Terminals (cmd, PowerShell, Windows Terminal): the pill says Sparkpen does not work in terminals, and a running command (for example `ping -t localhost`) is NOT interrupted.
- [ ] Text with Windows line endings (`\r\n`) round-trips without doubled blank lines.
- [ ] The log is at `%LOCALAPPDATA%\sparkpen\sparkpen.log`; Copy diagnostics shows "windows 10.0.xxxxx".
- [ ] Own API key saved in Windows Credential Manager (entry "fixgrammar") and read back after a restart.
- [ ] `npm run tauri build` makes an NSIS installer under `src-tauri/target/release/bundle/nsis/`; it installs for the current user without an admin prompt and the app starts.

## Upgrade from a version with the hosted service (manual)

- [ ] With no saved key and `"provider": "hosted"` in `settings.json`: the window opens on the API key step with a notice.
- [ ] With a saved Gemini key and `"provider": "hosted"`: the provider becomes Gemini, a notice says so, and a fix works.
- [ ] The next launch shows no notice.

## Keychain notes

- **Unsigned dev builds re-prompt for Keychain access after each rebuild** (macOS). Each rebuild has a
  new ad-hoc signature, so macOS no longer recognises the app as the one it trusted. Choose "Always
  Allow" again; a build signed with a stable Apple Developer ID does not do this. It is a developer-only
  annoyance, not a bug in the app.
- **Linux without a Secret Service** (headless, or no gnome-keyring/KWallet): API keys cannot be
  saved, and the AI tab shows the install-a-keyring message. To reproduce: run with no
  `org.freedesktop.secrets` provider.
