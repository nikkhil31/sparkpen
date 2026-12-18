#!/usr/bin/env bash
# Real-app smoke test (macOS, local only; never in CI).
#
# Opens a TextEdit document with a typo, selects it, launches the app with SPARKPEN_TEST_FIX=1
# (one fix 2 s after launch, no keypress) and asserts that
#   1. the app log has a "✓ fixed" line, and
#   2. the document text really changed.
#
# Why local only: the synthetic copy/paste needs Accessibility permission for whatever launches
# this script (your terminal), and the fix uses your REAL settings and credentials (one fix of
# one short sentence). CI runners have neither.
#
# Usage:  v2/scripts/smoke.sh [path to the Sparkpen binary]
#   Build one first:  npm run tauri build -- --bundles app
#   (default: src-tauri/target/release/bundle/macos/Sparkpen.app/Contents/MacOS/sparkpen)
#   A plain `cargo build` binary has no bundled frontend and will not do. Quit any running
#   Sparkpen first: it is single-instance.
set -euo pipefail

[ "$(uname)" = "Darwin" ] || { echo "smoke.sh is macOS-only"; exit 2; }
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
bin="${1:-$here/../src-tauri/target/release/bundle/macos/Sparkpen.app/Contents/MacOS/sparkpen}"
[ -x "$bin" ] || { echo "no executable at $bin (build one, or pass a path)"; exit 2; }
if pgrep -x sparkpen >/dev/null; then echo "Sparkpen is already running; quit it first"; exit 2; fi

log="$(mktemp -t sparkpen-smoke)"
clip="$(mktemp -t sparkpen-clip)"
pbpaste >"$clip" 2>/dev/null || true # the user's clipboard (text only), put back on exit
docs_before="$(osascript -e 'tell application "TextEdit" to count documents' 2>/dev/null || echo 0)"
made_doc=0
cleanup() {
  # Close ONLY the document this script made, never anything the user has open: it is the front
  # document and the count went up by exactly one. If unsure, leave it open.
  if [ "$made_doc" = 1 ]; then
    docs_now="$(osascript -e 'tell application "TextEdit" to count documents' 2>/dev/null || echo 0)"
    if [ "$docs_now" = "$((docs_before + 1))" ]; then
      osascript -e 'tell application "TextEdit" to close document 1 saving no' >/dev/null 2>&1 || true
    else
      echo "note: left the TextEdit test document open (document count changed unexpectedly)"
    fi
  fi
  [ -n "${pid:-}" ] && kill "$pid" 2>/dev/null || true
  pbcopy <"$clip" 2>/dev/null || true
  rm -f "$log" "$clip"
}
trap cleanup EXIT

original="their going to the libary tomorow."
osascript <<EOF
tell application "TextEdit"
  activate
  make new document with properties {text:"$original"}
end tell
EOF
made_doc=1
sleep 1

# The synthetic Cmd+A goes to whatever is in front: make sure that is TextEdit, or do nothing.
front="$(osascript -e 'tell application "System Events" to get name of first application process whose frontmost is true')"
if [ "$front" != "TextEdit" ]; then
  echo "FAIL: TextEdit is not in front (front is '$front'); refusing to send Cmd+A"
  exit 1
fi
osascript -e 'tell application "System Events" to keystroke "a" using command down'

SPARKPEN_TEST_FIX=1 "$bin" >"$log" 2>&1 &
pid=$!

# 2 s start delay + model call + paste + the app's own 6 s tail before it exits.
for _ in $(seq 1 60); do
  grep -qE "✓ fixed|^\[sparkpen\].*(! |× )" "$log" && break
  sleep 1
done
sleep 1

if ! grep -q "✓ fixed" "$log"; then
  echo "FAIL: no '✓ fixed' in the log. Last lines:"
  tail -n 25 "$log"
  exit 1
fi

after="$(osascript -e 'tell application "TextEdit" to get text of document 1')"
if [ "$after" = "$original" ]; then
  echo "FAIL: the log says fixed but the document is unchanged"
  exit 1
fi
case "$after" in
  *library*) echo "PASS: '$original' -> '$after'" ;;
  *) echo "FAIL: document is now '$after' (expected the typo 'libary' to be fixed)"; exit 1 ;;
esac
