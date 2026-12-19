#!/usr/bin/env bash
# Builds the on-chain programs to target/deploy/<name>.so.
# Usage: scripts/build-programs.sh [program ...]   (default: all three)
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"
cd "$REPO_ROOT"
mkdir -p "$TIDELOCK_DEPLOY_DIR"
targets=("$@")
[ ${#targets[@]} -gt 0 ] || targets=("${TIDELOCK_PROGRAMS[@]}")
for p in "${targets[@]}"; do
  cargo build-sbf --manifest-path "programs/$p/Cargo.toml" --sbf-out-dir "$TIDELOCK_DEPLOY_DIR"
done
ls -l "$TIDELOCK_DEPLOY_DIR"/*.so
