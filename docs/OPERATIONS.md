# Operations

All commands run in WSL (Ubuntu) from the repo root. **Devnet only.**

## Build, test, lint

```sh
scripts/build-programs.sh          # cargo build-sbf → target/deploy/*.so
scripts/test.sh                    # LiteSVM unit + integration + fuzz (48 cases)
TIDELOCK_FUZZ_CASES=300 cargo test -p tidelock-tests --test fuzz_invariants
scripts/lint.sh                    # rustfmt --check + clippy -D warnings
scripts/clean.sh                   # free disk space (shared target dir)
```

TypeScript (Windows or WSL):

```sh
npm install
npm run sdk:test                   # SDK unit tests
npm run app:build                  # dashboard production build
```

## Local validator and end-to-end test

```sh
scripts/localnet.sh                # validator with the 3 programs at their real ids
TIDELOCK_E2E_RPC=http://127.0.0.1:8899 npm test -w @tidelock/sdk
# Against devnet, funding test wallets from a keypair instead of the faucet:
# TIDELOCK_E2E_RPC=https://api.devnet.solana.com TIDELOCK_E2E_FUNDER=<keypair.json> npm test -w @tidelock/sdk
```

## IDL and SDK regeneration

```sh
for p in tidelock_vesting tidelock_airdrop tidelock_voter; do
  anchor idl build -p $p -o idl/$p.json
done
npm run sdk:generate               # Codama → sdk/src/generated
```

## Devnet deployment

Program keypairs are in `keys/` (gitignored, backup in `~/tidelock-keys`).
The deploy wallet is `~/.config/solana/tidelock-devnet.json`.

```sh
solana balance -u devnet           # see the cost table below
scripts/deploy-devnet.sh tidelock_vesting
scripts/deploy-devnet.sh tidelock_airdrop
scripts/deploy-devnet.sh tidelock_voter
```

Measured on devnet (2026-12-19): a program account holds about 2.58 SOL of
rent per MB, and a deploy also needs a temporary buffer of the same size
(refunded when the deploy finishes):

| Program | Size | Program account balance |
|---|---:|---:|
| tidelock_vesting | 425.5 KB | 1.10 SOL |
| tidelock_airdrop | 254.2 KB | 0.65 SOL |
| tidelock_voter | 184.1 KB | 0.47 SOL |

Deploying all three cost 2.10 SOL in total. Keep about 3.5 SOL in the
wallet before a full redeploy to cover the largest buffer. Record each
deploy in `docs/DEPLOYMENTS.md`.

## Verifiable build

Needs Docker and `cargo install solana-verify`:

```sh
solana-verify build --library-name tidelock_vesting
solana-verify get-executable-hash target/deploy/tidelock_vesting.so
solana-verify get-program-hash -u devnet 9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL
# then, to publish the verification:
solana-verify verify-from-repo -u devnet --program-id 9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL \
  https://github.com/MohammadMohid03/TideLock- --library-name tidelock_vesting --mount-path .
```

## Upgrade authority → Squads multisig (last step)

1. Create a 2-of-3 multisig on devnet at <https://devnet.squads.so>.
2. Copy its **vault** address.
3. `scripts/set-upgrade-authority.sh tidelock_vesting <vault>` (repeat per program).
4. Future upgrades: `solana program write-buffer`, then
   `solana program set-buffer-authority <buffer> --new-buffer-authority <vault>`.
   Then propose the upgrade in Squads.

The transfer is one-way, so do it only after the final deploy.

## Demo faucet

The dashboard's `/api/faucet` mints the TIDE demo token (see
`docs/DEPLOYMENTS.md`) with a throwaway devnet mint authority held in
`demo/faucet-authority.json`. On Vercel, set it as `DEMO_FAUCET_SECRET`.
Top it up with a little devnet SOL now and then: each new recipient
costs about 0.002 SOL of token-account rent.
