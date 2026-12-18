#!/usr/bin/env bash
# Runs publish.sh and promote.sh against a fake `gh` that keeps releases in a temp folder.
# No network. Needs jq and shasum.
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
T=$(mktemp -d)
trap 'rm -rf "$T"' EXIT
export FAKE="$T/hub" RELEASE_REPO=me/app RELEASE_TARGET=abc123
mkdir -p "$T/bin" "$FAKE"
echo PUBLIC >"$FAKE/visibility"

cat >"$T/bin/gh" <<'GH'
#!/usr/bin/env bash
set -euo pipefail
cmd="$1 ${2:-}"; shift 2
tag="${1:-}"; d="$FAKE/releases/$tag"
case "$cmd" in
  "repo view") cat "$FAKE/visibility" ;;
  "release view")
    [ -d "$d" ] || { echo "release not found" >&2; exit 1; }
    jq -n --argjson draft "$(cat "$d/draft")" --argjson pre "$(cat "$d/pre")" \
      --arg names "$(ls "$d/assets")" \
      '{isDraft:$draft, isPrerelease:$pre, assets:($names | split("\n") | map(select(. != "") | {name:.}))}' ;;
  "release create") mkdir -p "$d/assets"; echo true >"$d/draft"; echo true >"$d/pre" ;;
  "release upload")
    shift; clobber=0; files=()
    while [ $# -gt 0 ]; do
      case "$1" in -R) shift ;; --clobber) clobber=1 ;; *) files+=("$1") ;; esac
      shift
    done
    for f in "${files[@]}"; do
      [ "$clobber" = 1 ] || [ ! -e "$d/assets/$(basename "$f")" ] || { echo "asset exists" >&2; exit 1; }
      cp "$f" "$d/assets/"
    done ;;
  "release download")
    shift; pats=(); out=.
    while [ $# -gt 0 ]; do
      case "$1" in -R) shift ;; --pattern) pats+=("$2"); shift ;; --dir) out="$2"; shift ;; esac
      shift
    done
    mkdir -p "$out"; for p in "${pats[@]}"; do cp "$d/assets/$p" "$out/"; done ;;
  "release edit")
    for a in "$@"; do
      case "$a" in
        --draft=false) echo false >"$d/draft" ;;
        --prerelease) echo true >"$d/pre" ;;
        --prerelease=false) echo false >"$d/pre" ;;
        --latest) echo "$tag" >"$FAKE/latest" ;;
      esac
    done ;;
  "api repos/"*/commits/*) [ "${2:-x}" != "" ]; case "$tag$cmd" in *missing*) echo "gh: Not Found (HTTP 404)" >&2; exit 1 ;; esac ;;
  api\ *) [ -f "$FAKE/latest" ] || { echo "gh: Not Found (HTTP 404)" >&2; exit 1; }; cat "$FAKE/latest" ;;
  *) echo "fake gh: unknown: $cmd" >&2; exit 2 ;;
esac
GH
chmod +x "$T/bin/gh"
export PATH="$T/bin:$PATH"

dist() { # dist VERSION CONTENT -> a folder of fake build outputs
  local d="$T/dist-$1-$2" f
  mkdir -p "$d"
  for f in "Sparkpen_$1_universal.dmg" "Sparkpen.app.tar.gz" "Sparkpen.app.tar.gz.sig" "Sparkpen_$1_amd64.deb" "Sparkpen_$1_amd64.deb.sig"; do
    echo "$2 $f" >"$d/$f"
  done
  echo "$d"
}

fails=0
ok() { # ok NAME command... : must succeed
  local n="$1"; shift
  if "$@" >"$T/out" 2>&1; then echo "PASS  $n"; else echo "FAIL  $n"; cat "$T/out"; fails=1; fi
}
no() { # no NAME MESSAGE command... : must fail and say MESSAGE
  local n="$1" want="$2"; shift 2
  if ! "$@" >"$T/out" 2>&1 && grep -q "$want" "$T/out"; then echo "PASS  $n"; else echo "FAIL  $n"; cat "$T/out"; fails=1; fi
}
latest() { cat "$FAKE/latest" 2>/dev/null || echo none; }
is() { [ "$2" = "$3" ] && echo "PASS  $1" || { echo "FAIL  $1: got '$2', wanted '$3'"; fails=1; }; }

one=$(dist 1.0.0 a); two=$(dist 1.1.0 a)

echo PRIVATE >"$FAKE/visibility"
no "a private repository is refused" "not public" "$HERE/publish.sh" 1.0.0 "$one"
echo PUBLIC >"$FAKE/visibility"

ok "publish stages" "$HERE/publish.sh" 1.0.0 "$one"
is "it is a pre-release" "$(cat "$FAKE/releases/v1.0.0/draft")/$(cat "$FAKE/releases/v1.0.0/pre")" false/true
is "nothing is latest yet" "$(latest)" none
is "latest.json points at this release" "$(jq -r '.platforms["darwin-aarch64"].url' "$FAKE/releases/v1.0.0/assets/latest.json")" \
  https://github.com/me/app/releases/download/v1.0.0/Sparkpen_1.0.0_universal.app.tar.gz
ok "publishing the same files again is fine" "$HERE/publish.sh" 1.0.0 "$one"
no "different bytes are refused" "immutable" "$HERE/publish.sh" 1.0.0 "$(dist 1.0.0 b)"

ok "promote the first release" "$HERE/promote.sh" 1.0.0
is "1.0.0 is latest" "$(latest)" v1.0.0
ok "publishing a released version again changes nothing" "$HERE/publish.sh" 1.0.0 "$one"
is "still not a pre-release" "$(cat "$FAKE/releases/v1.0.0/pre")" false

no "promoting a version that was never staged fails" "no release" "$HERE/promote.sh" 9.9.9
ok "stage the next version" "$HERE/publish.sh" 1.1.0 "$two"
ok "promote it" "$HERE/promote.sh" 1.1.0
no "going back needs asking" "allow_older" "$HERE/promote.sh" 1.0.0
is "1.1.0 stays latest" "$(latest)" v1.1.0
ok "rollback" env ALLOW_OLDER=1 "$HERE/promote.sh" 1.0.0
is "1.0.0 is latest again" "$(latest)" v1.0.0

jq '.files.mac = "https://evil.test/x.dmg"' "$FAKE/releases/v1.1.0/assets/downloads.json" >"$T/bad" && cp "$T/bad" "$FAKE/releases/v1.1.0/assets/downloads.json"
no "a manifest pointing elsewhere is refused" "unexpected URL" "$HERE/promote.sh" 1.1.0

no "a commit GitHub does not have is refused" "is not on me/app" env RELEASE_TARGET=missing "$HERE/publish.sh" 2.0.0 "$(dist 2.0.0 a)"
is "and no release was created" "$(ls "$FAKE/releases" | grep -c 2.0.0)" 0
no "a rehearsal version is never promoted" "rehearsal" "$HERE/promote.sh" 2.0.0-rc.1

three=$(dist 1.2.0 a)
ok "stage without Windows" "$HERE/publish.sh" 1.2.0 "$three"
echo exe >"$three/Sparkpen_1.2.0_x64-setup.exe"; echo sig >"$three/Sparkpen_1.2.0_x64-setup.exe.sig"
no "nothing is added to a staged release" "untested" "$HERE/publish.sh" 1.2.0 "$three"

ok "stage with Windows" "$HERE/publish.sh" 1.3.0 "$(d=$(dist 1.3.0 a); echo exe >"$d/Sparkpen_1.3.0_x64-setup.exe"; echo sig >"$d/Sparkpen_1.3.0_x64-setup.exe.sig"; echo "$d")"
is "Windows is in latest.json" "$(jq -r '.platforms | has("windows-x86_64")' "$FAKE/releases/v1.3.0/assets/latest.json")" true
echo true >"$FAKE/releases/v1.3.0/draft"
no "a draft is not promoted" "still a draft" "$HERE/promote.sh" 1.3.0
ok "an unfinished draft is resumed" "$HERE/publish.sh" 1.3.0 "$T/dist-1.3.0-a"
jq '.platforms = {}' "$FAKE/releases/v1.3.0/assets/latest.json" >"$T/bad" && cp "$T/bad" "$FAKE/releases/v1.3.0/assets/latest.json"
no "an empty manifest is not promoted" "needs a url" "$HERE/promote.sh" 1.3.0

exit "$fails"
