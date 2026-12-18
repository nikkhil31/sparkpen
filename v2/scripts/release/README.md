# Releasing Sparkpen

Releases live on GitHub Releases of the public repository. Each release carries its own manifests:

```
v0.3.0
  Sparkpen_0.3.0_universal.dmg          download (macOS)
  Sparkpen_0.3.0_universal.app.tar.gz   updater bundle (macOS)
  Sparkpen_0.3.0_amd64.deb              download and Linux updater bundle
  Sparkpen_0.3.0_x64-setup.exe          Windows installer and updater bundle (optional)
  latest.json                           what the in-app updater reads
  downloads.json                        version, links and SHA-256 sums
```

Installed apps read `releases/latest/download/latest.json`. GitHub never counts a pre-release as
"latest", so a new version is published as a **pre-release** (staging) and reaches users only when
it is **promoted** to the latest release.

## One-time setup

1. The repository must be public (installed apps read it); `publish.sh` refuses a private one.
2. Repository secrets (Settings > Secrets and variables > Actions):
   - `TAURI_SIGNING_PRIVATE_KEY` (the CONTENTS of `~/.tauri/sparkpen-updater.key`) and
     `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` (empty for the current key)
   - Optional, once you have an Apple Developer account: `MACOS_CERTIFICATE` (base64 .p12 of
     a "Developer ID Application" certificate), `MACOS_CERTIFICATE_PASSWORD`,
     `MACOS_SIGNING_IDENTITY`, and for notarization `APPLE_ID`, `APPLE_PASSWORD`
     (app-specific password), `APPLE_TEAM_ID`. Without them builds are ad-hoc signed.
3. Only the owner may create `v*` tags (a tag ruleset), and outside contributors' workflow runs need approval: the signing key is available to workflows.
4. Back up the updater signing key. If it is lost, installed apps can never update.

## Ship a version

1. Bump the version in five files: `v2/package.json`, `v2/package-lock.json` (two places),
   `v2/src-tauri/Cargo.toml`, `v2/src-tauri/Cargo.lock` (the `sparkpen` entry) and
   `v2/src-tauri/tauri.conf.json`. Merge to `main`, then `git tag v0.3.0 && git push origin v0.3.0`.
   The Release workflow refuses a tag that does not match or is not on `main`. Pre-release tags
   such as `v0.3.0-rc.1` may come from any branch, for rehearsals.
2. The workflow builds, uploads to a draft, downloads each file again to compare it, adds the
   manifests and publishes a pre-release. Nothing reaches users yet.
3. **Test the update. Do not skip this.** Build the PREVIOUS version with the endpoint pointed at
   the pre-release, install it, press Check for updates:
   `npm run tauri build -- --config '{"bundle":{"createUpdaterArtifacts":false},"plugins":{"updater":{"endpoints":["https://github.com/nikkhil31/sparkpen/releases/download/v0.3.0/latest.json"]}}}'`
   On Ubuntu add `--bundles deb`, install with `sudo apt install ./<that>.deb`, and expect a
   password prompt, then the new version after restart.
4. Run the **Promote release** workflow with the version (or `local.sh promote 0.3.0`).

Versions are immutable. A re-run with identical files is a no-op; a re-run with different bytes
(a rebuild) stops with an error. Delete the release by hand or release a new version.

**Rollback:** run Promote with the older version and tick `allow_older` (or
`ALLOW_OLDER=1 v2/scripts/release/local.sh promote 0.2.9`). Installed apps never downgrade, so
also fix forward with a new version.

## Releasing without GitHub Actions

Use this when Actions is unavailable (for example blocked by billing). It runs the same
`publish.sh` and `promote.sh` the workflows run, through `v2/scripts/release/local.sh`
(`local.sh --help` lists everything). Run commands from the repo root in your OWN Terminal app.
Replace `0.2.4` with the version.

Order (do not skip any step, especially step 9):

1. **Bump** the version, merge to `main`, then `git checkout main && git pull`.
2. **Check**: `scripts/ci-local.sh frontend rust linux`, then
   `v2/scripts/release/local.sh check 0.3.0`. Every line must say PASS.
3. **Mac build** (about 20 minutes): `v2/scripts/release/local.sh build-mac`.
4. **Linux build**: `local.sh build-deb`. Docker Desktop must be running; it builds in an
   amd64 Ubuntu 22.04 container from the committed files only. The deb lands in
   `~/sparkpen-release/0.3.0/linux/`. A deb built on a newer Ubuntu will not install on 22.04.
   **Windows (optional)**: `local.sh build-windows` cross-builds the NSIS installer in Docker
   into `~/sparkpen-release/<version>/windows/`. It is not code-signed, so SmartScreen warns.
5. **Sign** on the Mac that holds the key: `local.sh sign-deb <path to the .deb>`, and the same
   for the Windows installer (alias `sign-exe`).
6. **Assemble**: `local.sh assemble` collects the five files (seven with Windows) into
   `release-dist-0.3.0/`. It fails on anything missing, duplicated or named for another version.
7. **Verify signatures**: `brew install minisign`, then `local.sh verify-sigs release-dist-0.3.0`.
8. **Stage**: `local.sh publish 0.3.0 release-dist-0.3.0` (needs `gh auth login`).
9. **Test the update** (step 3 of "Ship a version").
10. **Promote**: `local.sh promote 0.3.0`. It always asks for a typed `yes`.

Publishing creates the `v0.3.0` tag on GitHub, which also starts the Release workflow if Actions
is working. It builds everything, then stops at the upload because its build differs from yours;
the release does not change.

## Known limits

- Linux (Ubuntu/Debian) updates in the app through the deb. `latest.json` lists it under
  `linux-x86_64-deb` (and deliberately not `linux-x86_64`, which older installs would treat as an
  AppImage). The CLI signs the deb with the same updater key and writes `<name>.deb.sig`.
  Updating runs `pkexec dpkg -i`, so the user is asked for their password. `dpkg -i` cannot
  install NEW dependencies: do not add packages to `depends` in `src-tauri/tauri.conf.json`
  without saying in the release notes that users must install them first (or reinstall the deb
  with apt). Only x86_64 is built.
- Installed apps never downgrade (the updater only installs a higher version), so a bad Linux
  release is fixed forward with a new version.
- If the user cancels the pkexec password prompt, plugin 2.12.0 falls back to zenity/kdialog and
  then terminal sudo, which fails without a TTY. A cancel therefore shows as an install error,
  not a cancel; the app's Download fallback covers it.
- Without an Apple certificate, builds are ad-hoc signed and not notarized. Testers open the
  app once through System Settings, Privacy & Security, Open Anyway (or
  `xattr -dr com.apple.quarantine`), and **must re-grant Accessibility after every update**,
  because macOS ties that permission to the signature. A Developer ID certificate fixes both.
- Any other release in this repository must be created with `--latest=false`. If one becomes
  "latest", installed apps find no `latest.json` there and cannot update.
- Trust model: the update bundle is minisign-signed, but the manifests are not. Whoever can edit
  releases can publish a manifest that points at an older, validly signed bundle, and the
  .dmg/.deb have no signature beyond the SHA-256 values in `downloads.json`.
- The scripts are tested against a fake `gh` (`release.test.sh`), not yet against GitHub itself.
  Do an `-rc` rehearsal before the first real release.
