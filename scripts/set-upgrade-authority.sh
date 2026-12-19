#!/usr/bin/env bash
# Hands a program's upgrade authority to a Squads v4 multisig vault on
# devnet. ONE-WAY: after this only the multisig can upgrade the program.
#
#   scripts/set-upgrade-authority.sh tidelock_vesting <squads-vault-address>
#
# Create the multisig first at https://devnet.squads.so (or with the
# Squads CLI) and use its *vault* address (not the multisig PDA).
set -euo pipefail
source "$(dirname "$0")/wsl-env.sh"

program="${1:?program name, e.g. tidelock_vesting}"
vault="${2:?Squads vault address}"
url="https://api.devnet.solana.com"
id=$(solana-keygen pubkey "$TIDELOCK_KEYS_DIR/$program-keypair.json")

echo "Program:   $program ($id)"
echo "New upgrade authority (Squads vault): $vault"
solana program show "$id" -u "$url"
read -r -p "Type the program name to confirm this one-way change: " answer
[[ "$answer" == "$program" ]] || { echo "aborted"; exit 1; }

solana program set-upgrade-authority "$id" \
  --new-upgrade-authority "$vault" --skip-new-upgrade-authority-signer-check \
  --upgrade-authority "$TIDELOCK_WALLET" -u "$url"
solana program show "$id" -u "$url"
