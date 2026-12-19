#!/usr/bin/env bash
# Frees disk space at the end of a phase: removes the shared Cargo target dir
# and the repo's build output (keys/ is never touched).
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"
du -sh "$CARGO_TARGET_DIR" 2>/dev/null || true
rm -rf "$CARGO_TARGET_DIR" "$REPO_ROOT/target"
echo "cleaned $CARGO_TARGET_DIR and $REPO_ROOT/target"
