# Sparkpen (formerly fixgrammar)

Select text, press a global hotkey, and it is replaced in place with a grammar-corrected version.

## Layout
- `v2/` — the app: Tauri 2 (Rust backend in `v2/src-tauri/`, Vite + React 19 + Tailwind 4 + Radix frontend in `v2/src/`; the pill overlay is plain TS in `v2/src/pill.ts`). Work here.

## Run (macOS)
```bash
. "$HOME/.cargo/env"   # if cargo isn't on PATH
cd v2 && npm install && npm run tauri dev
```
Hotkey: Ctrl+Option+Shift+G (`ctrl+alt+shift+g`; Cmd+Shift+G clashes with Finder). The settings window (portrait, 440 wide, toolbar tabs) starts hidden; open it from the tray icon. On first run, or after a user of a removed provider is migrated without a saved key, it opens by itself and shows the welcome flow.

Platform support: macOS and Linux (X11 only, not Wayland). Windows is **in progress**: the backend is written (`input.rs` uses `SendInput`, `GetForegroundWindow` and `SetForegroundWindow` through `windows-sys`), but it has only been type-checked and unit-tested for its pure parts. It has not yet been run on a real Windows machine, and the release pipeline builds an installer that has not been tested on real machines yet. Run it with `npm run tauri dev` on Windows (Rust, Node and the WebView2 runtime; on Windows the `v2` paths and commands are the same); the manual checks are in `v2/TESTING.md` ("Windows").

## Architecture (`v2/src-tauri/src/`)
- `hotkey.rs` registers the global shortcut; `lib.rs` wires the app and runs each press on a worker thread.
- `flow.rs` runs capture (copy) → correct (parallel) → guarded paste. The clipboard and keyboard focus are shared, so only the copy and paste steps are locked.
- `input.rs` handles synthetic copy/paste and window focus per platform (xdotool on Linux, enigo on macOS, `windows-sys` on Windows, stub elsewhere).
- `provider.rs` corrects the text. `ProviderKind` is an own-key HTTP provider (Anthropic, the default; OpenAI; Gemini; OpenRouter). Settings written by old versions that used a hosted service (`hosted`, `claude-cli`) are migrated once (`settings::migrate_removed_service`).
- `crash.rs` keeps crash reports on the computer. Nothing is uploaded: Report a problem puts them in a prefilled GitHub issue or email.
- `secrets.rs` stores own-key API keys in the OS keyring. `settings.rs` is the settings file. `status.rs` is the shared app status the UI reads.
- `pill.rs` is the status overlay window.
- Frontend: `v2/src/App.tsx`, with `sections/`, `components/` and `hooks/`.
- Welcome flow: `v2/src/onboarding/` (pure step logic in `steps.ts`, all copy and the app name in `copy.ts`, screens in `screens/`). Progress is saved in settings (`onboarding_step`, `onboarding_done`) via `get_onboarding` / `set_onboarding` / `reset_onboarding`; `onboarded` still only means a real fix has worked. Preview it in a browser with `?mock=onboarding`; manual checks are in `v2/ONBOARDING-CHECKLIST.md`.

## Rename leftovers (the app was called fixgrammar)
- Keychain service stays `fixgrammar` in `secrets.rs` on purpose; changing it loses saved keys.
- `settings.rs` moves the old `fixgrammar` config folder to `sparkpen` once; `env.rs` reads `SPARKPEN_*` first, then `FIXGRAMMAR_*`; `commands::migrate_legacy_autostart` replaces the old login entry (release builds only).
- Brand art lives in `v2/brand/`; `npm run tauri icon brand/sparkpen-icon.svg` regenerates `src-tauri/icons/` (delete the android/ios folders it adds). The tray template icon is `icons/tray-template@2x.png`.

## macOS gotchas
- Needs Accessibility permission for whichever app launched it (the terminal or Claude desktop). Without it the log says "input unavailable". Restart the app after granting.
- `macos-private-api` (in `Cargo.toml` and `tauri.conf.json`) is required for the transparent pill window.
- Use raw keycodes (`Key::Other`) in `input.rs`, never `Key::Unicode`. Unicode keys make enigo query the keyboard layout, which must run on the main thread. The hotkey runs on a worker thread, so the app crashes.
- macOS has no `timeout(1)`. `provider.rs` enforces the timeout itself.
- Run the debug binary through `npm run tauri dev` only. Run directly, it has no dev server and the pill webview panics.

## Windows gotchas
- No `HOME`: logs and the crash queue live in `%LOCALAPPDATA%\sparkpen` (`log.rs::state_dir_for`), settings in `%APPDATA%\sparkpen`.
- Windows drops synthetic input sent to an elevated (administrator) window, so `send` refuses with a clear message instead of silently doing nothing.
- In a console (cmd, PowerShell, Windows Terminal, conhost, mintty…) Ctrl+C is an interrupt, so `send` refuses there (`is_terminal_exe`) instead of stopping the user's program. Editors with an integrated terminal (VS Code) cannot be told apart by program name.
- The hotkey's modifiers are still held when the handler runs. `release_modifiers` waits up to 1.5s for them to lift on their own (forcing them up while the hotkey's letter is still held makes that key auto-repeat and type it), then releases each side separately.
- `active_window` returns the window handle as a decimal string. Our own windows are reported as the bundle id (`input::is_own_window`) so the flow never re-activates itself.
- Never spawn a console tool without `CREATE_NO_WINDOW` (`diagnostics.rs` does it for `cmd /c ver`): a console flash looks like malware.
- Type-check the Windows code from a Mac: `rustup target add x86_64-pc-windows-msvc`, then `cargo check --target x86_64-pc-windows-msvc` fails on `ring` (needs MSVC headers). Copy the `windows` module of `input.rs` into a scratch crate that depends only on `windows-sys` to check it; the real check is the `rust-windows` CI job.

## Releases
- GitHub Releases of this repo. A new version is a pre-release until `promote.sh` marks it latest. See `v2/scripts/release/README.md`.

## Testing
- `SPARKPEN_TEST_FIX=1` runs one fix 2s after launch, without a keypress.
- Logs go to stdout with the `[sparkpen]` prefix. A result line is `✓ fixed`, `! …` or `× …`.
- `SPARKPEN_TEST_FIX` uses real input, real settings and real credentials, and the process exits 0 whatever happens. Check the log for `✓ fixed`, not the exit code.
- `cargo test` in `v2/src-tauri` runs unit tests (flow, provider, settings, hotkey, text, secrets, crash).
- Frontend: `npm run check` (types, lint, format, vitest), `npm run test:e2e` (Playwright against the Vite dev server with `?mock=` modes), `npm run check:csp` (after `npm run build`).
- CI is `.github/workflows/ci.yml`. `v2/TESTING.md` lists every layer, the opt-in provider contract suite, `scripts/smoke.sh` and the manual hotkey/paste/tray checklist.
- `scripts/ci-local.sh [frontend|rust|linux|release|all]` runs the CI jobs locally when GitHub Actions is unavailable (see `v2/TESTING.md`).
- `flow.rs` talks to the clipboard, keyboard, focus, model and pill through the `Env` trait, so ordering is unit-tested with a fake (`flow::tests`).
