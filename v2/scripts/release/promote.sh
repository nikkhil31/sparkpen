#!/usr/bin/env bash
# Mark a tested pre-release as the latest release, which is what installed apps read. Nothing is
# rebuilt or re-uploaded: users get exactly the files that were tested.
#
# Usage:  promote.sh <version>
# Env:    GH_TOKEN or an authenticated `gh`
#         RELEASE_REPO   owner/name (default: nikkhil31/sparkpen)
#         ALLOW_OLDER=1  deliberately go back to an older version (a rollback)
set -euo pipefail

VERSION="${1:?usage: promote.sh <version>}"
REPO="${RELEASE_REPO:-nikkhil31/sparkpen}"
TAG="v$VERSION"
PUBLIC="https://github.com/$REPO/releases/download/$TAG"
case "$VERSION" in *-*) echo "::error::$VERSION is a pre-release version (a rehearsal). It is never offered to users." >&2; exit 1 ;; esac
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

info=$(gh release view "$TAG" -R "$REPO" --json isDraft,assets) || { echo "::error::no release $TAG. Run the Release workflow for $VERSION first." >&2; exit 1; }
[ "$(echo "$info" | jq -r .isDraft)" = false ] || { echo "::error::$TAG is still a draft: publishing did not finish. Run the Release workflow again." >&2; exit 1; }

gh release download "$TAG" -R "$REPO" --pattern latest.json --pattern downloads.json --dir "$TMP" >/dev/null
for f in latest downloads; do
  got=$(jq -r .version "$TMP/$f.json")
  [ "$got" = "$VERSION" ] || { echo "::error::$f.json of $TAG is version '$got', not '$VERSION'." >&2; exit 1; }
done

# A broken or hand-edited manifest must not become what every app reads. (The URL loop below
# would not catch it: a failing jq inside `for` does not stop the script.)
jq -e '(.platforms | length > 0) and all(.platforms[]; .url and .signature)' "$TMP/latest.json" >/dev/null 2>&1 \
  || { echo "::error::latest.json: every platform needs a url and a signature" >&2; exit 1; }
jq -e '.files.mac and .files["linux-deb"]' "$TMP/downloads.json" >/dev/null 2>&1 \
  || { echo "::error::downloads.json needs files.mac and files.linux-deb" >&2; exit 1; }

# Every URL the manifests mention must be an asset of this very release.
assets=$(echo "$info" | jq -r '.assets[].name')
for url in $(jq -r '.platforms[].url' "$TMP/latest.json") $(jq -r '.files[]' "$TMP/downloads.json"); do
  case "$url" in "$PUBLIC"/*) ;; *) echo "::error::unexpected URL $url" >&2; exit 1 ;; esac
  echo "$assets" | grep -qxF "${url#"$PUBLIC"/}" || { echo "::error::$url is not an asset of $TAG" >&2; exit 1; }
done

# Refuse to go backwards by accident: a rollback must be asked for.
if cur=$(gh api "repos/$REPO/releases/latest" --jq .tag_name 2>"$TMP/latest.err"); then
  cur="${cur#v}"
  # sort -V ranks 0.3.0-rc.1 after 0.3.0, so compare with "-" swapped for "~".
  newest=$(printf '%s\n%s\n' "$cur" "$VERSION" | sed 's/-/~/' | sort -V | tail -1 | sed 's/~/-/')
  if [ "$cur" != "$VERSION" ] && [ "$newest" = "$cur" ] && [ "${ALLOW_OLDER:-}" != "1" ]; then
    echo "::error::the latest release is $cur, newer than $VERSION. Set allow_older to roll back on purpose." >&2
    exit 1
  fi
elif ! grep -q 'HTTP 404' "$TMP/latest.err"; then
  cat "$TMP/latest.err" >&2
  echo "::error::could not read the latest release; refusing to promote blind." >&2
  exit 1
fi

gh release edit "$TAG" -R "$REPO" --prerelease=false --latest >/dev/null
echo "promoted $VERSION: it is now the latest release"
