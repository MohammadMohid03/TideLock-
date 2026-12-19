#!/usr/bin/env bash
# Deploys (or upgrades) programs on DEVNET only, using the program keypairs
# in keys/ and the devnet wallet. Refuses any other cluster.
# Usage: scripts/deploy-devnet.sh [program ...]   (default: all three)
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"
cd "$REPO_ROOT"
URL="https://api.devnet.solana.com"
targets=("$@")
[ ${#targets[@]} -gt 0 ] || targets=("${TIDELOCK_PROGRAMS[@]}")
echo "wallet $(solana address -k "$TIDELOCK_WALLET"), balance $(solana balance -u "$URL" -k "$TIDELOCK_WALLET")"
for p in "${targets[@]}"; do
  so="$TIDELOCK_DEPLOY_DIR/$p.so"
  key="$TIDELOCK_KEYS_DIR/$p-keypair.json"
  [ -f "$so" ] || { echo "missing $so: run scripts/build-programs.sh $p" >&2; exit 1; }
  [ -f "$key" ] || { echo "missing $key" >&2; exit 1; }
  solana program deploy -u "$URL" -k "$TIDELOCK_WALLET" \
    --program-id "$key" --upgrade-authority "$TIDELOCK_WALLET" "$so"
  solana program show -u "$URL" "$(solana-keygen pubkey "$key")"
done
