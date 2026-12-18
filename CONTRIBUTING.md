# Contributing

Thanks for helping. Small, focused pull requests are easiest to review.

## Before you start

- For a bug, search the issues first. For a bigger change or a new feature, open an issue and
  describe it before writing code, so we agree it fits.
- Sparkpen replaces the selected text with a corrected version using your own API key. It does not
  run a server and sends no analytics. Changes that add network calls, tracking or accounts will
  not be accepted.
- By opening a pull request you agree that your contribution is licensed under Apache-2.0
  (section 5 of the licence).

## Set up

See `CLAUDE.md` (architecture, how to run, platform notes) and `v2/README.md` (the
checks CI runs). In short:

```bash
cd v2 && npm install && npm run tauri dev
```

## Before you push

```bash
cd v2 && npm run check           # types, lint, format, tests
cd v2/src-tauri && cargo fmt --check && cargo clippy --all-targets --locked -- -D warnings && cargo test --locked
```

UI changes: also run `npm run test:e2e`. See `v2/TESTING.md` for every layer and the manual
hotkey, paste and tray checklist that CI cannot run. Say in your pull request which platforms you
tested on.

## Pull requests

- Every pull request from outside the project needs the maintainer to approve its CI run first.
- Keep the diff small, add or update tests, and explain why, not only what.
- Releases are built and signed by the maintainer only.
