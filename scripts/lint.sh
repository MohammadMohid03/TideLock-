#!/usr/bin/env bash
# Formatting and lint gate (same as CI): fmt check + clippy with -D warnings.
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"
cd "$REPO_ROOT"
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
