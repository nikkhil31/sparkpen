# Sparkpen

**Select text in any app, press a hotkey, and it is replaced in place with a grammar-corrected version.**

![Animated demo: a sentence with mistakes is selected in a notes app, the hotkey is pressed, and the text is replaced with the corrected version](.github/demo.gif)

```
before:  Me and him goes to the store yesterday
after:   He and I went to the store yesterday.
```

It keeps your voice: a casual message stays casual. It runs only when you press the shortcut and
reads only the text you selected. There is no account and no server: the text goes straight from
your computer to the AI provider whose API key you saved, and your key stays in your operating
system's keychain.

## Install

Download the latest build for your system from the
[Releases page](https://github.com/nikkhil31/sparkpen/releases/latest).

- **macOS:** `.dmg`. Accessibility permission is needed the first time. Builds are not notarized yet: open
  the app once through System Settings, Privacy & Security, Open Anyway.
- **Linux:** `.deb` on Ubuntu or similar, X11 only (not Wayland).
- **Windows:** `.exe` installer for Windows 10 and 11 (64-bit Intel/AMD). It is not code-signed yet, so
  Windows may show a warning: click More info, then Run anyway.

Default hotkey: `Ctrl+Option+Shift+G` (macOS) / `Ctrl+Alt+Shift+G` (Linux and Windows). You can change it in Settings.

## Use your own key

Add an API key for Anthropic (the default), OpenAI, Google Gemini or OpenRouter in the AI tab.
Sparkpen does not include or resell any AI service.

## Build from source

```bash
cd v2 && npm install && npm run tauri dev
```

You need Node 22, Rust (stable) and the [Tauri 2 prerequisites](https://v2.tauri.app/start/prerequisites/).
See [`CLAUDE.md`](CLAUDE.md) for the architecture and platform notes, [`v2/TESTING.md`](v2/TESTING.md) for the tests,
and [`CONTRIBUTING.md`](CONTRIBUTING.md) to help.

## Repository

| Folder | What it is |
|---|---|
| `v2/` | The app: Tauri 2 (Rust) + React. |
| `v2/src-tauri/` | Rust backend: hotkey, capture and paste, providers, settings. |
| `v2/src/` | The settings window and welcome flow. |
| `v2/scripts/release/` | How releases are built and published. |

## Licence

Apache-2.0, see [`LICENSE`](LICENSE). The name and logo are trademarks: see [`TRADEMARKS.md`](TRADEMARKS.md).
