#!/usr/bin/env bash
# Release Sparkpen from your own machines when GitHub Actions is not available.
# Wraps the same publish.sh / promote.sh the CI uses. See README.md ("Releasing without GitHub
# Actions") for the exact order. Works with bash 3.2 (macOS). Never prints a secret.
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO="$(cd "$HERE/../../.." && pwd)"
V2="$REPO/v2"
CONF="$V2/src-tauri/tauri.conf.json"
KEYFILE="$HOME/.tauri/sparkpen-updater.key"
OUT_ROOT="${SPARKPEN_RELEASE_OUT:-$HOME/sparkpen-release}"
RELEASE_REPO="${RELEASE_REPO:-nikkhil31/sparkpen}"

usage() {
  cat <<'EOF'
Usage: local.sh <command> [args] [--yes] [--skip]

Commands, in the order you normally use them:
  check VERSION         Versions in tauri.conf.json, Cargo.toml and package.json equal VERSION,
                        tracked files unchanged, no untracked source files, HEAD is on origin/main (skipped for -rc versions).
  build-mac [VERSION]   (on the Mac) Universal .dmg and updater bundle, signed with the updater
                        key. Needs a clean checkout.
  build-deb [VERSION]   (Docker Desktop must be running) Linux amd64 .deb inside ubuntu:22.04
                        (emulated on Apple Silicon, 15 to 60+ minutes). Output:
                        ~/sparkpen-release/VERSION/linux/. On an amd64 Ubuntu 22.04 machine you
                        can build natively instead (see the README).
  build-windows [VERSION]  (Docker Desktop must be running) Windows x64 NSIS installer, cross-built
                        in a Linux container with cargo-xwin (about 10 to 20 minutes, much of it the
                        first download). Output: ~/sparkpen-release/VERSION/windows/. Optional: a
                        release without it publishes as before. It is not code-signed (SmartScreen).
  sign-deb FILE         (on the Mac that holds ~/.tauri/sparkpen-updater.key) writes FILE.sig.
                        Works for the .deb and for the Windows -setup.exe (alias: sign-exe).
  assemble [DIST] [PATH...]  Collect the 5 release files (7 with the Windows installer and its
                        signature, if ~/sparkpen-release/VERSION/windows/ has them) into the EMPTY directory DIST
                        (default: release-dist-VERSION in the repo, which git ignores).
                        PATH can be extra files or folders to search (e.g. where you copied the deb).
  verify-sigs DIST      Check the .sig files (two, or three with Windows) against the public key in tauri.conf.json
                        (needs minisign: brew install minisign). --skip only helps this command
                        run without minisign; publish always requires it.
  publish VERSION DIST  Upload as a GitHub pre-release (needs `gh auth login`). Users unaffected.
  promote VERSION       Marks it as the latest release: this is what users get. Always asks
                        for a typed yes, even with --yes. ALLOW_OLDER=1 to go back.

Flags: --yes skips the typed "yes" questions, except for promote. --skip: see verify-sigs.
Env:   RELEASE_REPO (default: nikkhil31/sparkpen), SPARKPEN_RELEASE_OUT.
EOF
}

die() { echo "ERROR: $*" >&2; exit 1; }
QUIET_NEXT=0
next() { [ "$QUIET_NEXT" = 1 ] || { echo; echo "NEXT: $*"; }; }
have() { command -v "$1" >/dev/null 2>&1; }

# Files and folders removed when the script ends (one EXIT trap for everything).
CLEAN=""
cleanup() { local p; for p in $CLEAN; do rm -rf "$p"; done; }
trap cleanup EXIT
trap 'cleanup; exit 130' INT
trap 'cleanup; exit 143' TERM HUP
add_clean() { CLEAN="$CLEAN $1"; }

# Decide the base64 decode flag once (GNU: -d, old macOS: -D).
if echo | base64 -d >/dev/null 2>&1; then B64=-d; else B64=-D; fi
b64d() { base64 "$B64"; }

YES=0; SKIP=0
# confirm MESSAGE [strict]: "strict" ignores --yes (promote).
confirm() {
  echo "Repository: $RELEASE_REPO"
  echo "$1"
  [ "$YES" = 1 ] && [ "${2:-}" != strict ] && return 0
  printf 'Type yes to continue: '
  local a; read -r a || a=""
  [ "$a" = "yes" ] || die "cancelled"
}

conf_version() { jq -r .version "$CONF"; }
cargo_version() { grep -m1 '^version' "$V2/src-tauri/Cargo.toml" | sed -E 's/version *= *"([^"]+)".*/\1/'; }
pkg_version() { jq -r .version "$V2/package.json"; }
is_rc() { case "$1" in *-*) return 0 ;; *) return 1 ;; esac; }

need_tools() { local t; for t in "$@"; do have "$t" || die "$t is not installed"; done; }

# ---- check ----------------------------------------------------------------------------------
cmd_check() {
  local want="${1:?usage: local.sh check VERSION}" bad=0 got
  need_tools jq git
  pass() { echo "PASS  $1"; }
  fail() { echo "FAIL  $1"; bad=1; }
  got=$(conf_version);  [ "$got" = "$want" ] && pass "tauri.conf.json is $want" || fail "tauri.conf.json is $got, wanted $want"
  got=$(cargo_version); [ "$got" = "$want" ] && pass "Cargo.toml is $want" || fail "Cargo.toml is $got, wanted $want"
  got=$(pkg_version);   [ "$got" = "$want" ] && pass "package.json is $want" || fail "package.json is $got, wanted $want"
  got=$(jq -r .version "$V2/package-lock.json"); [ "$got" = "$want" ] && pass "package-lock.json (top) is $want" || fail "package-lock.json (top) is $got, wanted $want"
  got=$(jq -r '.packages[""].version' "$V2/package-lock.json"); [ "$got" = "$want" ] && pass "package-lock.json (packages) is $want" || fail "package-lock.json (packages) is $got, wanted $want"
  got=$(awk '/^name = "sparkpen"$/ {getline; gsub(/version = |"/, ""); print; exit}' "$V2/src-tauri/Cargo.lock")
  [ "$got" = "$want" ] && pass "Cargo.lock (sparkpen) is $want" || fail "Cargo.lock (sparkpen) is '$got', wanted $want"
  if [ -z "$(git -C "$REPO" status --porcelain --untracked-files=no)" ]; then pass "tracked files are unchanged"; else fail "tracked files have uncommitted changes (git status)"; fi
  if [ -z "$(git -C "$REPO" status --porcelain -- v2/src v2/src-tauri v2/public v2/index.html | grep '^??' | grep -v ' v2/brand/export' || true)" ]; then pass "no untracked source files"; else fail "untracked files under v2/src, v2/src-tauri, v2/public or v2/index.html: they would be bundled (git status)"; fi
  if is_rc "$want"; then
    echo "SKIP  main check (pre-release version)"
  else
    git -C "$REPO" fetch -q origin main || echo "WARN  could not fetch origin/main; using the local copy"
    if git -C "$REPO" merge-base --is-ancestor HEAD origin/main 2>/dev/null; then
      pass "HEAD is on origin/main"
    else
      fail "HEAD is not on origin/main (merge your change first, then git pull)"
    fi
  fi
  [ "$bad" = 0 ] || die "check failed"
  next "on the Mac: local.sh build-mac"
}

require_checked() {
  local v="${1:-$(conf_version)}"
  ( cmd_check "$v" ) >/dev/null 2>&1 || { ( cmd_check "$v" ) >&2 || true; die "refusing to build: run 'local.sh check $v' and fix every FAIL first"; }
  echo "$v"
}

# ---- build-mac ------------------------------------------------------------------------------
mac_bundle_dirs() { echo "$V2/src-tauri/target/universal-apple-darwin/release/bundle"; echo "$V2/src-tauri/target/release/bundle"; }

cmd_build_mac() {
  [ "$(uname -s)" = Darwin ] || die "build-mac runs on a Mac"
  need_tools jq git npm cargo codesign
  local v; v=$(require_checked "${1:-}")
  [ -f "$KEYFILE" ] || die "updater key not found at $KEYFILE"
  confirm "Build Sparkpen $v for macOS (universal). This takes a long time."
  mac_bundle_dirs | while IFS= read -r d; do rm -rf "$d"; done
  rustup target add aarch64-apple-darwin x86_64-apple-darwin >/dev/null 2>&1 || echo "WARN  rustup target add failed; continuing"
  # npm ci runs install scripts of third-party packages: keep the signing key out of its environment.
  ( cd "$V2" && env -u TAURI_SIGNING_PRIVATE_KEY -u TAURI_SIGNING_PRIVATE_KEY_PASSWORD npm ci )
  (
    cd "$V2"
    export CI=true APPLE_SIGNING_IDENTITY=-
    export SPARKPEN_GIT_SHA; SPARKPEN_GIT_SHA=$(git -C "$REPO" rev-parse HEAD)
    export TAURI_SIGNING_PRIVATE_KEY; TAURI_SIGNING_PRIVATE_KEY=$(cat "$KEYFILE")
    export TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}"
    npm run tauri build -- --target universal-apple-darwin --bundles dmg,app
  )
  local app="$V2/src-tauri/target/universal-apple-darwin/release/bundle/macos/Sparkpen.app"
  codesign --verify --deep --strict "$app" || die "codesign verification failed"
  echo "codesign OK"
  echo "Built:"
  find "$V2/src-tauri/target/universal-apple-darwin/release/bundle" -type f \( -name '*.dmg' -o -name '*.app.tar.gz' -o -name '*.app.tar.gz.sig' \)
  next "build the deb on an amd64 machine (local.sh build-deb), copy it here, then local.sh sign-deb <deb>"
}

# ---- build-deb ------------------------------------------------------------------------------
cmd_build_deb() {
  need_tools docker git jq
  local v; v=$(require_checked "${1:-}")
  have docker && docker info >/dev/null 2>&1 || die "Docker Desktop is not running; start it first"
  echo "This builds an amd64 Ubuntu 22.04 container (emulated on Apple Silicon) and takes 15 to 60+ minutes."
  echo "Note: on an amd64 Ubuntu 22.04 machine you can build natively instead (see the README)."
  confirm "Build the .deb for $v in ubuntu:22.04 (downloads packages, takes a long time)."
  local work out; work=$(mktemp -d); out="$OUT_ROOT/$v/linux"; mkdir -p "$out"
  add_clean "$work"
  rm -f "$out"/*.deb "$out"/*.deb.sig   # never pick up an old build or signature
  # Exactly the committed files: no node_modules or target from the Mac leak into the container.
  git -C "$REPO" archive HEAD | tar -x -C "$work"
  export SPARKPEN_GIT_SHA; SPARKPEN_GIT_SHA=$(git -C "$REPO" rev-parse HEAD)
  # -e NAME (no value) passes the variable through without it appearing on the command line.
  docker run --rm --platform linux/amd64 \
    -e SPARKPEN_GIT_SHA -e DEBIAN_FRONTEND=noninteractive \
    -v "$work:/work" -v "$out:/out" ubuntu:22.04 bash -euo pipefail -c '
      apt-get update
      apt-get install -y curl ca-certificates gnupg build-essential pkg-config file git \
        libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev xvfb xdotool
      curl -fsSL https://deb.nodesource.com/setup_22.x | bash -
      apt-get install -y nodejs
      curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
      . "$HOME/.cargo/env"
      cd /work/v2
      npm ci
      npm run tauri build -- --bundles deb --config "{\"bundle\":{\"createUpdaterArtifacts\":false}}"
      deb=$(find src-tauri/target -path "*/release/bundle/deb/*.deb" -type f)
      [ "$(echo "$deb" | wc -l)" -eq 1 ] || { echo "expected one deb, got: $deb"; exit 1; }
      cp "$deb" /out/
      echo "--- package info"
      dpkg-deb -I "/out/$(basename "$deb")" | grep -E "^ (Version|Depends):"
    '
  unset SPARKPEN_GIT_SHA
  echo "Built:"; ls -l "$out"/*.deb
  next "copy that .deb to the Mac, then: local.sh sign-deb <path to .deb>"
}

# ---- build-windows --------------------------------------------------------------------------
cmd_build_windows() {
  need_tools docker git jq
  local v; v=$(require_checked "${1:-}")
  have docker && docker info >/dev/null 2>&1 || die "Docker Desktop is not running; start it first"
  echo "This cross-builds the Windows installer in a Linux container (cargo-xwin + NSIS)."
  echo "It downloads Microsoft's Windows SDK and CRT headers on first use (you accept Microsoft's licence)."
  echo "The installer is NOT code-signed: Windows SmartScreen will warn when it is run."
  confirm "Build the Windows installer for $v (downloads tools; the first run takes a long time)."
  local work out; work=$(mktemp -d); out="$OUT_ROOT/$v/windows"; mkdir -p "$out"
  add_clean "$work"
  rm -f "$out"/*-setup.exe "$out"/*-setup.exe.sig   # never pick up an old build or signature
  git -C "$REPO" archive HEAD | tar -x -C "$work"
  export SPARKPEN_GIT_SHA; SPARKPEN_GIT_SHA=$(git -C "$REPO" rev-parse HEAD)
  # Named volumes keep the cargo and SDK caches between runs. The repo copy is mounted, never the
  # working tree, so the Mac's node_modules and target folders are never touched.
  docker run --rm \
    -e SPARKPEN_GIT_SHA -e DEBIAN_FRONTEND=noninteractive \
    -v "$work:/work" -v "$out:/out" -v sparkpen-win-cache:/cache -v sparkpen-win-cargo:/usr/local/cargo/registry \
    rust:1-bookworm bash -euo pipefail -c '
      apt-get update -qq
      # libayatana-appindicator3-dev is only here because the Tauri CLI refuses to run without it.
      apt-get install -y -qq --no-install-recommends nsis lld llvm clang curl ca-certificates pkg-config \
        libssl-dev xz-utils libayatana-appindicator3-dev
      curl -fsSL https://deb.nodesource.com/setup_22.x | bash -
      apt-get install -y -qq nodejs
      rustup target add x86_64-pc-windows-msvc
      export CARGO_INSTALL_ROOT=/cache/tools PATH=/cache/tools/bin:$PATH XWIN_CACHE_DIR=/cache/xwin CARGO_TARGET_DIR=/cache/target
      command -v cargo-xwin >/dev/null || cargo install --locked cargo-xwin
      cd /work/v2
      npm ci --no-audit --no-fund
      # The cache volume outlives the run and the bundler never clears this folder: without this a
      # second version would find two installers.
      rm -rf /cache/target/x86_64-pc-windows-msvc/release/bundle/nsis
      npm run tauri build -- --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis \
        --config "{\"bundle\":{\"createUpdaterArtifacts\":false}}"
      exe=$(find /cache/target/x86_64-pc-windows-msvc/release/bundle/nsis -name "*-setup.exe" -type f)
      [ "$(echo "$exe" | wc -l)" -eq 1 ] || { echo "expected one installer, got: $exe"; exit 1; }
      cp "$exe" /out/
    '
  unset SPARKPEN_GIT_SHA
  echo "Built:"; ls -l "$out"/*-setup.exe
  next "local.sh sign-deb $out/<that .exe>   (signs it with the updater key; alias sign-exe)"
}

# ---- sign-deb -------------------------------------------------------------------------------
cmd_sign_deb() {
  local deb="${1:?usage: local.sh sign-deb DEB}"
  [ -f "$deb" ] || die "no such file: $deb"
  [ -f "$KEYFILE" ] || die "updater key not found at $KEYFILE (run this on the Mac that holds it)"
  need_tools npx
  [ -d "$V2/node_modules" ] || die "run 'npm ci' in v2 first (build-mac does this)"
  rm -f "$deb.sig"
  # The password (empty for the current key) is read from the environment, never the command line.
  ( cd "$V2" && TAURI_SIGNING_PRIVATE_KEY_PASSWORD="${TAURI_SIGNING_PRIVATE_KEY_PASSWORD:-}" npx tauri signer sign -f "$KEYFILE" "$(cd "$(dirname "$deb")" && pwd)/$(basename "$deb")" )
  [ -s "$deb.sig" ] || die "no $deb.sig was produced"
  echo "Signed: $deb.sig"
  next "local.sh assemble <empty dir> <folder with the deb>"
}

# ---- assemble -------------------------------------------------------------------------------
find_one() { # find_one <pattern> <dir...> -> exactly one path
  local pat="$1"; shift
  local m="" d r
  for d in "$@"; do
    [ -e "$d" ] || continue
    if [ -f "$d" ]; then
      case "$(basename "$d")" in $pat) m="$m$d"$'\n' ;; esac
    else
      r=$(find "$d" -type f -name "$pat" 2>/dev/null || true)
      [ -z "$r" ] || m="$m$r"$'\n'
    fi
  done
  m=$(printf '%s' "$m" | grep . | sort -u || true)
  [ -n "$m" ] || die "missing: no file matching $pat"
  [ "$(printf '%s\n' "$m" | wc -l | tr -d ' ')" -eq 1 ] || die "ambiguous: several files match $pat:"$'\n'"$m"
  printf '%s\n' "$m"
}

cmd_assemble() {
  need_tools jq
  local v; v=$(conf_version)
  local dist="${1:-$REPO/release-dist-$v}"; [ $# -eq 0 ] || shift
  mkdir -p "$dist"
  [ -z "$(ls -A "$dist")" ] || die "$dist is not empty; use a new empty folder"
  local dirs; dirs="$(mac_bundle_dirs)"$'\n'"$OUT_ROOT/$v/linux"
  local search=() d
  while IFS= read -r d; do search+=("$d"); done <<EOF
$dirs
EOF
  for d in "$@"; do search+=("$d"); done
  local dmg tgz tgzsig deb debsig win="" winsig=""
  dmg=$(find_one '*.dmg' "${search[@]}")
  tgz=$(find_one '*.app.tar.gz' "${search[@]}")
  tgzsig=$(find_one '*.app.tar.gz.sig' "${search[@]}")
  deb=$(find_one '*.deb' "${search[@]}")
  debsig=$(find_one '*.deb.sig' "${search[@]}")
  # Windows is optional: only the folder build-windows writes to is searched, so a stale installer
  # from somewhere else is never picked up by accident.
  if ls "$OUT_ROOT/$v/windows"/*-setup.exe >/dev/null 2>&1; then
    win=$(find_one '*-setup.exe' "$OUT_ROOT/$v/windows")
    winsig=$(find_one '*-setup.exe.sig' "$OUT_ROOT/$v/windows") || die "the Windows installer is not signed: local.sh sign-deb $win"
    [ "$(basename "$winsig")" = "$(basename "$win").sig" ] || die "signature $(basename "$winsig") does not belong to $(basename "$win")"
    case "$(basename "$win")" in *"_${v}_"*) ;; *) die "$(basename "$win") does not contain _${v}_ (stale build?)" ;; esac
  fi
  [ "$(basename "$tgzsig")" = "$(basename "$tgz").sig" ] || die "signature $(basename "$tgzsig") does not belong to $(basename "$tgz")"
  [ "$(basename "$debsig")" = "$(basename "$deb").sig" ] || die "signature $(basename "$debsig") does not belong to $(basename "$deb")"
  case "$(basename "$dmg")" in *"_${v}_"*) ;; *) die "$(basename "$dmg") does not contain _${v}_ (stale build?)" ;; esac
  case "$(basename "$deb")" in *"_${v}_"*) ;; *) die "$(basename "$deb") does not contain _${v}_ (stale build?)" ;; esac
  if have plutil; then
    local bv; bv=$(tar -xzOf "$tgz" Sparkpen.app/Contents/Info.plist 2>/dev/null | plutil -extract CFBundleShortVersionString raw - 2>/dev/null || true)
    if [ -z "$bv" ]; then echo "WARN  could not read the app version inside $(basename "$tgz")"
    elif [ "$bv" != "$v" ]; then die "$(basename "$tgz") contains app version $bv, not $v (stale build?)"
    else echo "PASS  app bundle version is $bv"; fi
  fi
  local f
  local files=("$dmg" "$tgz" "$tgzsig" "$deb" "$debsig")
  [ -z "$win" ] || files+=("$win" "$winsig")   # optional, and quoted so a path with a space survives
  for f in "${files[@]}"; do cp "$f" "$dist/"; done
  echo "Collected into $dist:"; ls -l "$dist"
  next "local.sh verify-sigs $dist"
}

# ---- verify-sigs ----------------------------------------------------------------------------
cmd_verify_sigs() {
  local dist="${1:?usage: local.sh verify-sigs DIST}"
  if ! have minisign; then
    echo "!!!!!! minisign is NOT installed: signatures were NOT checked !!!!!!"
    echo "Install it with:  brew install minisign"
    [ "$SKIP" = 1 ] && { echo "continuing because of --skip"; next "local.sh publish <version> $dist"; return 0; }
    exit 1
  fi
  local t; t=$(mktemp -d); add_clean "$t"
  jq -r '.plugins.updater.pubkey' "$CONF" | b64d >"$t/pub"
  local sig bad=0 file count
  count=$(find "$dist" -maxdepth 1 -type f -name '*.sig' | wc -l | tr -d ' ')
  local expected=2
  ls "$dist"/*-setup.exe >/dev/null 2>&1 && expected=3   # a Windows installer must come with its signature
  [ "$count" = "$expected" ] && [ -f "$dist"/*.app.tar.gz.sig ] 2>/dev/null && [ -f "$dist"/*.deb.sig ] 2>/dev/null \
    || die "expected exactly $expected signatures (*.app.tar.gz.sig, *.deb.sig and, with Windows, *-setup.exe.sig) in $dist, found $count"
  [ "$expected" = 2 ] || [ -f "$dist"/*-setup.exe.sig ] 2>/dev/null || die "the Windows installer has no *-setup.exe.sig"
  for sig in "$dist"/*.sig; do
    file="${sig%.sig}"
    [ -f "$file" ] || { echo "FAIL  $(basename "$sig"): no matching file"; bad=1; continue; }
    tr -d '\n' <"$sig" | b64d >"$t/sig"
    if minisign -V -p "$t/pub" -m "$file" -x "$t/sig" >/dev/null 2>&1; then
      echo "PASS  $(basename "$file")"
    else
      echo "FAIL  $(basename "$file")"; bad=1
    fi
  done
  [ "$bad" = 0 ] || die "signature check failed"
  next "local.sh publish <version> $dist"
}

# ---- publish / promote ----------------------------------------------------------------------
cmd_publish() {
  local v="${1:?usage: local.sh publish VERSION DIST}" dist="${2:?usage: local.sh publish VERSION DIST}"
  need_tools gh git jq shasum
  [ -d "$dist" ] || die "no such folder: $dist"
  echo "Checking the files first (no upload)..."
  DRY_RUN=1 "$HERE/publish.sh" "$v" "$dist" >/dev/null || die "the files do not pass publish.sh checks"
  echo "Files look right. Checking signatures (minisign is required here)..."
  SKIP=0; QUIET_NEXT=1
  have minisign || die "minisign is required to publish: brew install minisign"
  cmd_verify_sigs "$dist" || die "signature check failed"
  QUIET_NEXT=0
  echo "Signatures verified."
  confirm "Upload $v as a PRE-RELEASE (users are not affected until promote)."
  # The tag goes on the commit that was built, which `check` requires to be the checked-out one.
  dist=$(cd "$dist" && pwd)
  ( export RELEASE_REPO; cd "$REPO" && RELEASE_NOTES="Sparkpen $v" "$HERE/publish.sh" "$v" "$dist" )
  next "TEST the update (README step 9), then: local.sh promote $v"
}

cmd_promote() {
  local v="${1:?usage: local.sh promote VERSION}"
  need_tools gh jq
  confirm "PROMOTE $v: every installed app will be offered $v from now on." strict
  ( export RELEASE_REPO; [ "${ALLOW_OLDER:-}" = 1 ] && export ALLOW_OLDER; "$HERE/promote.sh" "$v" )
  next "git pull main."
}

# ---- main -----------------------------------------------------------------------------------
n=$#
while [ "$n" -gt 0 ]; do
  a="$1"; shift; n=$((n - 1))
  case "$a" in
    --yes) YES=1 ;;
    --skip) SKIP=1 ;;
    *) set -- "$@" "$a" ;;
  esac
done

cmd="${1:-}"
[ $# -eq 0 ] || shift
case "$cmd" in
  check) cmd_check "$@" ;;
  build-mac) cmd_build_mac "$@" ;;
  build-deb) cmd_build_deb "$@" ;;
  build-windows) cmd_build_windows "$@" ;;
  sign-deb | sign-exe) cmd_sign_deb "$@" ;;
  assemble) cmd_assemble "$@" ;;
  verify-sigs) cmd_verify_sigs "$@" ;;
  publish) cmd_publish "$@" ;;
  promote) cmd_promote "$@" ;;
  "" | -h | --help | help) usage ;;
  *) usage >&2; die "unknown command: $cmd" ;;
esac
