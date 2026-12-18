# Sparkpen v2

Tauri 2 app: Rust backend in `src-tauri/`, Vite + React frontend in `src/`.
See the repository `CLAUDE.md` for architecture and how to run it, and `CONTRIBUTING.md` before opening a pull request.

## Checks

CI (`.github/workflows/`) runs exactly these commands. A pull request that fails any of them cannot be merged.
Run them locally before you push.

**Frontend** (from `v2/`):

```bash
npm run check          # typecheck + eslint (zero warnings) + prettier + tests
npm run format         # fix formatting
```

**Rust** (from `v2/src-tauri/`; `RUSTFLAGS="-D warnings"` matches CI):

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

`input.rs` has separate Linux, macOS and Windows code. Clippy only compiles the one for your OS; CI runs all three,
but run it on your own OS before you push.

**Dependencies and secrets** (also run weekly in CI, because advisories appear after code is merged):

```bash
npm audit --audit-level=high                       # from v2/
cargo deny check advisories bans sources licenses   # from v2/src-tauri/ (cargo install --locked cargo-deny)
gitleaks git --redact --config .gitleaks.toml      # from the repo root
```

## Repository settings (owner)

- `main`: require a pull request and the status checks `frontend`, `rust`, `rust-macos`, `rust-windows`, `release` and `secrets` (a job skipped because a PR didn't touch its files counts as passing; `audit` runs weekly, don't require it). Block force pushes and deletion.
- Tags `v*`: only the owner may create them (a tag ruleset). A tag starts the Release workflow, which uses the signing secrets.
- Actions: require approval for all outside contributors' workflow runs. Secrets are never given to fork pull requests.
- Enable Dependabot alerts and security updates, secret scanning with push protection, and private vulnerability reporting.
