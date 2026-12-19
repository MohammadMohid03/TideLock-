#!/usr/bin/env bash
# Builds the programs, then runs every Rust test (LiteSVM suite included).
# Usage: scripts/test.sh [extra cargo test args]
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"
cd "$REPO_ROOT"
"$REPO_ROOT/scripts/build-programs.sh" >/dev/null
cargo test --workspace "$@"
