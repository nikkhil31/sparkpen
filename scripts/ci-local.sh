#!/usr/bin/env bash
# Local stand-in for GitHub Actions when it is unavailable. It mirrors the `frontend`, `rust`
# (in Docker) and `rust-macos` (native) jobs of .github/workflows/ci.yml, and optionally `release`.
# It does NOT run `npm ci` or `playwright install`.
# Usage: scripts/ci-local.sh [frontend|rust|linux|release|all]...   (default: frontend)
#   frontend  v2: typecheck, lint, format:check, test, build, check:csp, test:e2e
#   rust      v2/src-tauri on this machine (macOS native): fmt, clippy, test (own target dir)
#   linux     the Rust checks in a rust:1-bookworm Docker container (needs Docker Desktop running)
#   release   v2: tauri build --no-bundle, then check:csp (slow)
#   all       frontend, rust, linux and release
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
[ $# -eq 0 ] && set -- frontend
JOBS=()
for a in "$@"; do
  case "$a" in
    all) JOBS+=(frontend rust linux release) ;;
    frontend | rust | linux | release) JOBS+=("$a") ;;
    *) echo "unknown job: $a (use frontend, rust, linux, release or all)" >&2; exit 2 ;;
  esac
done

case " ${JOBS[*]} " in
  *" linux "*)
    if ! docker info >/dev/null 2>&1; then
      echo "Docker is not running. Start Docker Desktop and try again." >&2
      exit 1
    fi
    ;;
esac

RESULTS=()
FAILED=0
step() {
  local name="$1"
  shift
  echo
  echo "=== $name ==="
  # A failing step is recorded and the remaining steps still run; the real exit code is kept.
  local code=0
  "$@" || code=$?
  if [ "$code" -eq 0 ]; then
    RESULTS+=("PASS  $name")
  else
    RESULTS+=("FAIL  $name (exit $code)")
    FAILED=1
  fi
}
in_dir() {
  local dir="$1"
  shift
  (cd "$ROOT/$dir" && "$@")
}

# Prefix for the cargo commands only. A separate target dir keeps the dev build cache valid.
RUST_ENV=(env RUSTFLAGS="-D warnings" RUSTDOCFLAGS="-D warnings" CARGO_TARGET_DIR="$ROOT/v2/src-tauri/target/ci-local")

for job in "${JOBS[@]}"; do
  case "$job" in
    frontend)
      step "frontend: npm run typecheck" in_dir v2 npm run typecheck
      step "frontend: npm run lint" in_dir v2 npm run lint
      step "frontend: npm run format:check" in_dir v2 npm run format:check
      step "frontend: npm test" in_dir v2 npm test
      step "frontend: release script tests" in_dir v2 scripts/release/release.test.sh
      step "frontend: npm run build" in_dir v2 npm run build
      step "frontend: npm run check:csp" in_dir v2 npm run check:csp
      step "frontend: npm run test:e2e" in_dir v2 npm run test:e2e
      ;;
    rust)
      step "rust: cargo fmt --check" in_dir v2/src-tauri cargo fmt --check
      step "rust: cargo clippy" in_dir v2/src-tauri "${RUST_ENV[@]}" cargo clippy --all-targets --locked -j 4 -- -D warnings
      step "rust: cargo test" in_dir v2/src-tauri "${RUST_ENV[@]}" cargo test --locked -j 4
      ;;
    linux)
      step "linux: docker (fmt, clippy, test under xvfb)" docker run --rm \
        -v "$ROOT":/work -w /work/v2/src-tauri \
        -v sparkpen-cargo-target:/work/v2/src-tauri/target \
        -v sparkpen-cargo-registry:/usr/local/cargo/registry \
        -e RUSTFLAGS="-D warnings" -e RUSTDOCFLAGS="-D warnings" -e CARGO_BUILD_JOBS=4 \
        rust:1-bookworm bash -c '
          set -euo pipefail
          apt-get update -qq
          apt-get install -y -qq libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev libxdo-dev libssl-dev xvfb xdotool
          rustup component add clippy rustfmt
          cargo fmt --check
          cargo clippy --all-targets --locked -- -D warnings
          xvfb-run -a cargo test --locked
        '
      ;;
    release)
      step "release: tauri build --no-bundle" in_dir v2 npm run tauri build -- --no-bundle
      step "release: npm run check:csp" in_dir v2 npm run check:csp
      ;;
  esac
done

echo
echo "=== Summary ==="
printf '%s\n' "${RESULTS[@]}"
if [ "$FAILED" -eq 0 ]; then
  echo "PASS"
else
  echo "FAIL"
  exit 1
fi
