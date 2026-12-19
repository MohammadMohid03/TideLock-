#!/usr/bin/env bash
# Starts a local validator with the three Tidelock programs preloaded at
# their real addresses (build them first with scripts/build-programs.sh).
# RPC: http://127.0.0.1:8899. Ledger in a temp dir, reset on every start.
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"

args=()
for p in "${TIDELOCK_PROGRAMS[@]}"; do
  so="$TIDELOCK_DEPLOY_DIR/$p.so"
  [[ -f "$so" ]] || { echo "missing $so: run scripts/build-programs.sh" >&2; exit 1; }
  id=$(grep -oP 'declare_id!\("\K[^"]+' "$REPO_ROOT/programs/$p/src/lib.rs")
  args+=(--bpf-program "$id" "$so")
done

exec solana-test-validator --reset --quiet --ledger "${TMPDIR:-/tmp}/tidelock-ledger" "${args[@]}" "$@"
