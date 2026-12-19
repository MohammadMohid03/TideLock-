#!/usr/bin/env bash
# Shared environment for building Tidelock inside WSL/Linux.
# One Cargo target dir on the Linux filesystem (compiling through /mnt/c is
# several times slower); only the deployable .so files are copied into the
# repo's target/deploy/.
export PATH="$HOME/.local/share/solana/install/active_release/bin:$HOME/.avm/bin:$HOME/.cargo/bin:$PATH"
REPO_ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export REPO_ROOT
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$HOME/.cache/tidelock-target}"
export TIDELOCK_DEPLOY_DIR="$REPO_ROOT/target/deploy"
export TIDELOCK_KEYS_DIR="${TIDELOCK_KEYS_DIR:-$REPO_ROOT/keys}"
export TIDELOCK_WALLET="${TIDELOCK_WALLET:-$HOME/.config/solana/tidelock-devnet.json}"
TIDELOCK_PROGRAMS=(tidelock_vesting tidelock_airdrop tidelock_voter)
export TIDELOCK_PROGRAMS
