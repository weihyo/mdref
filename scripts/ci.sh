#!/usr/bin/env bash
set -euo pipefail

CARGO="${CARGO:-cargo}"

case "${RUNNER_OS:-$(uname -s)}" in
  Linux) os="linux" ;;
  macOS | Darwin) os="macos" ;;
  Windows | MINGW* | MSYS* | CYGWIN*) os="windows" ;;
  *)
    echo "Unsupported OS: ${RUNNER_OS:-$(uname -s)}" >&2
    exit 2
    ;;
esac

case "${1:-}" in
  fmt)
    "$CARGO" fmt --all -- --check
    ;;
  lint)
    "$CARGO" clippy --locked --all-targets --all-features -- -D warnings
    if [[ "$os" == linux ]]; then
      "$CARGO" test --locked --benches --no-run
    fi
    ;;
  doc)
    RUSTDOCFLAGS="-D warnings" "$CARGO" doc --locked --no-deps
    ;;
  test)
    "$CARGO" test --locked --all-features --no-fail-fast
    if [[ "$os" == windows ]]; then
      "$CARGO" test --locked --all-features --lib windows_directory_move -- --include-ignored
    fi
    ;;
  *)
    echo "Usage: $0 <fmt|lint|doc|test>" >&2
    exit 2
    ;;
esac
