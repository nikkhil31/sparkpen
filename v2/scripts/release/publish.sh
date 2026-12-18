#!/usr/bin/env bash
# Upload a built release to GitHub Releases as a PRE-RELEASE. Installed apps read
# releases/latest/download/latest.json, and "latest" never means a pre-release, so nothing here
# reaches users until promote.sh. Testers point a build at this release's own latest.json.
#
# Order matters: the release is a draft while the binaries are uploaded and each one is downloaded
# again and compared by SHA-256; only then are the manifests added and the draft made visible.
# A failure earlier leaves a draft that nobody can see.
#
# Usage:  publish.sh <version> <dist-dir>
# Env:    GH_TOKEN or an authenticated `gh`
#         RELEASE_REPO     owner/name of the PUBLIC repository (default: nikkhil31/sparkpen)
#         RELEASE_NOTES    optional text for the release and latest.json "notes"
#         RELEASE_TARGET   commit for the tag if it does not exist yet (default: the checked-out one)
#         ALLOW_PRIVATE=1  publish to a private repository anyway (rehearsals: apps cannot read it)
#         DRY_RUN=1        check the files and print what would be uploaded and the two manifests.
#                          No network access.
#
# Works with bash 3.2 (macOS) and newer: no mapfile.
set -euo pipefail

VERSION="${1:?usage: publish.sh <version> <dist-dir>}"
DIST="${2:?usage: publish.sh <version> <dist-dir>}"
DRY_RUN="${DRY_RUN:-}"
REPO="${RELEASE_REPO:-nikkhil31/sparkpen}"
NOTES="${RELEASE_NOTES:-Sparkpen $VERSION}"
TAG="v$VERSION"
PUBLIC="https://github.com/$REPO/releases/download/$TAG"

TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# Exactly one match for a glob, or fail loudly. A missing installer must stop the release.
one() {
  local pattern="$1" matches
  matches=$(find "$DIST" -type f -name "$pattern" | sort)
  [ -n "$matches" ] || { echo "::error::no file matching $pattern in $DIST" >&2; exit 1; }
  [ "$(echo "$matches" | wc -l | tr -d ' ')" -eq 1 ] || {
    echo "::error::more than one file matching $pattern in $DIST:" >&2
    echo "$matches" >&2
    exit 1
  }
  echo "$matches"
}

# Like `one`, but a missing file is fine: prints nothing. Used for the Windows installer, which
# older releases do not have. More than one match is still an error.
maybe_one() {
  local pattern="$1" matches
  matches=$(find "$DIST" -type f -name "$pattern" | sort)
  [ -n "$matches" ] || return 0
  [ "$(echo "$matches" | wc -l | tr -d ' ')" -eq 1 ] || {
    echo "::error::more than one file matching $pattern in $DIST:" >&2
    echo "$matches" >&2
    exit 1
  }
  echo "$matches"
}

sha_of() { shasum -a 256 "$1" | awk '{print $1}'; }

# --- locate the artifacts -----------------------------------------------------------------
DMG=$(one '*.dmg')
APP_TGZ=$(one '*.app.tar.gz')
APP_SIG=$(one '*.app.tar.gz.sig')
DEB=$(one '*.deb')
# The CLI signs the deb because createUpdaterArtifacts is on. A deb without its .sig would make
# the updater reject the update, so stop here instead.
DEB_SIG=$(one '*.deb.sig')
# Each signature must belong to its own artifact (a stale .sig would be advertised otherwise).
[ "$(basename "$APP_SIG")" = "$(basename "$APP_TGZ").sig" ] || { echo "::error::$(basename "$APP_SIG") does not belong to $(basename "$APP_TGZ")" >&2; exit 1; }
[ "$(basename "$DEB_SIG")" = "$(basename "$DEB").sig" ] || { echo "::error::$(basename "$DEB_SIG") does not belong to $(basename "$DEB")" >&2; exit 1; }

# Windows is optional: a release without an installer publishes exactly as before. With one, its
# signature is required for the same reason as the deb's, and the version must match.
WIN_EXE=$(maybe_one '*-setup.exe')
WIN_SIG=""
if [ -n "$WIN_EXE" ]; then
  WIN_SIG=$(one '*-setup.exe.sig')
  [ "$(basename "$WIN_SIG")" = "$(basename "$WIN_EXE").sig" ] || { echo "::error::$(basename "$WIN_SIG") does not belong to $(basename "$WIN_EXE")" >&2; exit 1; }
  case "$(basename "$WIN_EXE")" in
    *"_${VERSION}_"*) ;;
    *) echo "::error::$(basename "$WIN_EXE") does not contain _${VERSION}_. It looks like a build of another version; clean the dist dir and rebuild." >&2; exit 1 ;;
  esac
elif [ -n "$(maybe_one '*-setup.exe.sig')" ]; then
  echo "::error::a Windows signature is present but its *-setup.exe is not" >&2
  exit 1
fi

DMG_NAME="Sparkpen_${VERSION}_universal.dmg"
APP_NAME="Sparkpen_${VERSION}_universal.app.tar.gz"
DEB_NAME="Sparkpen_${VERSION}_amd64.deb"
WIN_NAME="Sparkpen_${VERSION}_x64-setup.exe"

# A stale file from an older build must never be published under the new version number.
for f in "$DMG" "$DEB"; do
  case "$(basename "$f")" in
    *"_${VERSION}_"*) ;;
    *)
      echo "::error::$(basename "$f") does not contain _${VERSION}_. It looks like a build of another version; clean the dist dir and rebuild." >&2
      exit 1
      ;;
  esac
done

make_manifests() {
# `signature` is the CONTENTS of the .sig file, not a URL. The universal bundle serves both
# macOS architectures. The Linux deb is listed under `linux-x86_64-deb` only: the updater
# looks up that key when the running binary is marked as a deb install. There is deliberately
# no plain `linux-x86_64` key, which older installs without the marker would treat as an
# AppImage and try to install a .deb as one. Windows (`windows-x86_64`) is the NSIS installer
# itself: the updater downloads the .exe and runs it, and `signature` is the contents of its .sig.
# Absent unless this release has an installer.
WIN_URL="" WIN_SIG_TEXT="" WIN_SHA=""
if [ -n "$WIN_EXE" ]; then
  WIN_URL="$PUBLIC/$WIN_NAME"
  WIN_SIG_TEXT=$(cat "$WIN_SIG")
  WIN_SHA=$(sha_of "$WIN_EXE")
fi
jq -n \
  --arg version "$VERSION" \
  --arg notes "$NOTES" \
  --arg pub_date "$(date -u +%Y-%m-%dT%H:%M:%SZ)" \
  --arg url "$PUBLIC/$APP_NAME" \
  --arg deb_url "$PUBLIC/$DEB_NAME" \
  --rawfile sig "$APP_SIG" \
  --rawfile deb_sig "$DEB_SIG" \
  --arg win_url "$WIN_URL" \
  --arg win_sig "$WIN_SIG_TEXT" \
  '{version: $version, notes: $notes, pub_date: $pub_date,
    platforms: ({
      "darwin-aarch64": {signature: ($sig | rtrimstr("\n")), url: $url},
      "darwin-x86_64":  {signature: ($sig | rtrimstr("\n")), url: $url},
      "linux-x86_64-deb": {signature: ($deb_sig | rtrimstr("\n")), url: $deb_url}
    } + (if $win_url != "" then {"windows-x86_64": {signature: ($win_sig | rtrimstr("\n")), url: $win_url}} else {} end))}' >"$TMP/latest.json"

# `checksums` lets the site show SHA-256 values next to the downloads, which matters because
# the dmg and deb are not notarized. The app's manual update check reads `version` from here.
jq -n \
  --arg version "$VERSION" \
  --arg mac "$PUBLIC/$DMG_NAME" \
  --arg deb "$PUBLIC/$DEB_NAME" \
  --arg mac_sha "$(sha_of "$DMG")" \
  --arg deb_sha "$(sha_of "$DEB")" \
  --arg win "$WIN_URL" \
  --arg win_sha "$WIN_SHA" \
  '{version: $version,
    files: ({mac: $mac, "linux-deb": $deb} + (if $win != "" then {windows: $win} else {} end)),
    checksums: ({mac: $mac_sha, "linux-deb": $deb_sha} + (if $win != "" then {windows: $win_sha} else {} end))}' >"$TMP/downloads.json"
}

# The assets under their published names (GitHub names an asset after the file).
mkdir "$TMP/assets"
cp "$DMG" "$TMP/assets/$DMG_NAME"
cp "$APP_TGZ" "$TMP/assets/$APP_NAME"
cp "$DEB" "$TMP/assets/$DEB_NAME"
NAMES="$DMG_NAME $APP_NAME $DEB_NAME"
if [ -n "$WIN_EXE" ]; then
  cp "$WIN_EXE" "$TMP/assets/$WIN_NAME"
  NAMES="$NAMES $WIN_NAME"
fi

if [ "$DRY_RUN" = "1" ]; then
  echo "DRY RUN: nothing is uploaded."
  echo "would upload to $REPO $TAG:"
  for name in $NAMES; do echo "  $name"; done
  make_manifests
  echo "--- latest.json"; cat "$TMP/latest.json"
  echo "--- downloads.json"; cat "$TMP/downloads.json"
  exit 0
fi

visibility=$(gh repo view "$REPO" --json visibility --jq .visibility) || { echo "::error::cannot read the repository $REPO" >&2; exit 1; }
if [ "$visibility" != "PUBLIC" ] && [ "${ALLOW_PRIVATE:-}" != "1" ]; then
  echo "::error::$REPO is not public, so installed apps could not download anything from it." >&2
  exit 1
fi

# The tag is created on this commit, so GitHub has to have it. Checked before anything is uploaded.
target="${RELEASE_TARGET:-$(git rev-parse HEAD)}"
gh api "repos/$REPO/commits/$target" --jq .sha >/dev/null || { echo "::error::commit $target is not on $REPO. Push it first." >&2; exit 1; }

# --- 1. the release, as a draft -------------------------------------------------------------
# state: none | draft | staged | released
if info=$(gh release view "$TAG" -R "$REPO" --json isDraft,isPrerelease,assets 2>"$TMP/view.err"); then
  state=$(echo "$info" | jq -r 'if .isDraft then "draft" elif .isPrerelease then "staged" else "released" end')
  present=$(echo "$info" | jq -r '.assets[].name')
elif grep -qi 'not found' "$TMP/view.err"; then
  state=none present=""
else
  cat "$TMP/view.err" >&2
  exit 1
fi

if [ "$state" = none ]; then
  gh release create "$TAG" -R "$REPO" --draft --prerelease --target "$target" --title "Sparkpen $VERSION" --notes "$NOTES" >/dev/null
  state=draft
fi

# --- 2. binaries: upload what is missing, then check every one ------------------------------
# A version is immutable. An identical asset means a previous run got this far; a different one
# means this version was already published from another build.
for name in $NAMES; do
  if ! echo "$present" | grep -qxF "$name"; then
    [ "$state" = draft ] || { echo "::error::$TAG is already $state and has no $name. Adding to it would ship something untested: release a new version." >&2; exit 1; }
    echo "upload $name ($(wc -c <"$TMP/assets/$name" | tr -d ' ') bytes)"
    gh release upload "$TAG" "$TMP/assets/$name" -R "$REPO" >/dev/null
  fi
  rm -rf "$TMP/got"
  gh release download "$TAG" -R "$REPO" --pattern "$name" --dir "$TMP/got" >/dev/null
  if [ "$(sha_of "$TMP/got/$name")" != "$(sha_of "$TMP/assets/$name")" ]; then
    echo "::error::$name in $TAG differs from the local file. A version is immutable: delete the $TAG release by hand or release a new version." >&2
    exit 1
  fi
done

if [ "$state" != draft ]; then
  echo "$VERSION is already $state with identical files; nothing to do."
  exit 0
fi

# --- 3. manifests, then make the pre-release visible ----------------------------------------
make_manifests
gh release upload "$TAG" "$TMP/latest.json" "$TMP/downloads.json" -R "$REPO" --clobber >/dev/null
gh release edit "$TAG" -R "$REPO" --draft=false --prerelease >/dev/null
echo "staged $VERSION as a pre-release. Test it, then run the Promote workflow."
