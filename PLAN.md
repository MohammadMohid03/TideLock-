# Tidelock: build plan

A token launch and vesting suite on Solana: vesting, staking of locked tokens,
Realms governance, Merkle airdrops and OTC allocation transfers, with a
TypeScript SDK and a live dashboard on devnet.

Goal: a second portfolio project that matches the most common well-paid Solana
jobs on Upwork (token vesting, staking, governance and launches), and that a
client can try from a public link.

> Working name. Rename it any time before Phase 5 (the domain and npm package
> come last).

---

## Ground rules (same as Ferrox)

- **Devnet and localnet only.** No mainnet keys and no real funds. Every page
  says "Devnet" plainly.
- No `unwrap()`/`expect()` outside tests and startup. `unsafe` only with a
  `// SAFETY:` note.
- Every phase ends with: tests green, clippy clean, docs updated, a short
  summary, a checklist with verify commands, and 2–3 Upwork bullets.
- Keys are never committed: `*-keypair.json`, `.env*` and `demo/` are
  gitignored from the first commit.
- Commits are authored by MohammadMohid03 only, with **no Claude co-author or
  attribution lines**.
- Disk space: one shared Cargo target directory, cleaned at the end of each
  phase (Ferrox's grew to 32 GB).

## Toolchain

Reuse what Ferrox already installed: Rust 1.100.1, Anchor 1.2.2, Agave 4.4.2,
Node 22. Added in Phase 0:

| Tool | Why |
|---|---|
| LiteSVM | In-process Solana runtime: fast Rust tests without a validator |
| Trident | Fuzzing (already used in Ferrox) |
| Codama | Generates the TypeScript client from the IDL |
| `@solana/kit` + wallet adapter | Dashboard and SDK |
| Next.js | Dashboard, hosted on Vercel |
| `solana-verify` | Verifiable builds (needs Docker) |
| Squads (devnet) | Multisig that holds the programs' upgrade authority |

---

## Architecture

### Programs (Rust / Anchor)

Three programs, so the project also shows cross-program calls (CPI):

1. **`tidelock_vesting`**: the core.
   - Project config, vesting schedules, staking, clawback and OTC transfers.
2. **`tidelock_airdrop`**: Merkle distributor.
   - Claims either pay out at once or CPI into `tidelock_vesting` to create a
     vesting schedule for the claimer.
3. **`tidelock_voter`**: SPL Governance (Realms) voter-weight plugin.
   - Reads vesting and stake accounts and writes a `VoterWeightRecord`.

### Accounts in `tidelock_vesting`

| Account | Seeds | Holds |
|---|---|---|
| `Project` | `project`, mint, admin | admin (later the multisig), mint, token program, vault, treasury for clawbacks, staking settings |
| `Vault` | `vault`, project | token account owned by the program; holds every locked token |
| `Schedule` | `schedule`, project, beneficiary, id | total, released, start, cliff, end, period, kind (linear / cliff / milestones), revocable, revoked |
| `StakePool` | `stake_pool`, project | reward vault, reward rate, `acc_reward_per_share` (u128), total staked |
| `StakePosition` | `stake`, schedule | staked amount, reward debt, lock multiplier |
| `Listing` | `listing`, schedule | OTC price, quote mint, seller, expiry |

### Rules that must always hold (tested with fuzzing)

- The vault always holds at least what every schedule still owes:
  `vault >= Σ (total − released − clawed back)`.
- `released <= vested_at(now) <= total` for every schedule.
- Rewards are paid exactly once; total rewards paid ≤ reward vault funding.
- A clawed-back or revoked schedule has no active stake position.
- An OTC sale moves the remaining schedule unchanged: same cliff, end and
  clawback rules.

### Security points to design in, and write up in the report

- **Token-2022 support:**
  - Use `transfer_checked` everywhere.
  - Measure the vault's balance change, so tokens with transfer fees are
    accounted for correctly.
  - **Refuse mints with a permanent delegate** (it could drain the vault).
  - Refuse transfer hooks, or explicitly allow-list them.
  - Warn about mints that have a freeze authority.
- Integer math only, with u128 intermediates; rounding always favors the
  protocol.
- Every account constraint checked (owner, seeds, `has_one`), plus negative
  tests for each one.
- Admin actions go through a multisig; programs are upgradeable only by the
  multisig.

### Off-chain

- **TypeScript SDK** (`@tidelock/sdk`): generated with Codama, plus helpers for
  vesting math, Merkle proofs and CSV import. Published to npm.
- **Dashboard** (Next.js on Vercel). It reads the chain directly through RPC,
  so the live demo needs no paid server.
  - *Admin:* create a project, upload an investor CSV to create every
    schedule (batched transactions with a progress bar), fund staking
    rewards, claw back, build an airdrop.
  - *Investor:* unlock timeline chart, claim, stake/unstake, OTC list/buy,
    and a link to vote in Realms.
  - *Public demo mode:* a devnet faucet for the demo token, so anyone can try
    it in a minute.
- **Optional indexer:** the Ferrox indexer reused for history and analytics.
  Useful locally and not needed for the live demo.

---

## Phases

### Phase 0: setup (short)
- Create the repo: Anchor workspace with 3 programs, the SDK and the
  dashboard folders.
- `.gitignore`, CI skeleton (fmt, clippy, tests), README stub.
- Program keypairs, kept in a gitignored folder.
- Devnet wallet funded. Deploying needs a few SOL; the devnet faucet has
  limits, so you'll sign in to faucet.solana.com with GitHub.
- **Done when:** an empty program builds, deploys to devnet and CI is green.

### Phase 1: vesting core
- Instructions: `create_project`, `create_schedule` (and batch),
  `fund_vault`, `claim`, `revoke`/`clawback`, `update_admin`.
- Linear, cliff and milestone schedules; Token-2022 checks.
- LiteSVM unit tests, property tests on the vesting math, negative tests for
  every constraint.
- **Done when:** all of the above is tested and deployed to devnet, and the
  compute-unit cost of each instruction is recorded.

### Phase 2: staking locked tokens
- `init_stake_pool`, `fund_rewards`, `stake`, `unstake`, `claim_rewards`.
- Reward-per-share accumulator and optional lock multipliers.
- Clawback settles rewards and closes the stake in the same instruction.
- First Trident fuzz targets for the invariants above.
- **Done when:** the fuzzer runs clean for a bounded time in CI.

### Phase 3: Merkle airdrops + OTC transfers
- `tidelock_airdrop`: `create_distributor`, `claim` (instant or vesting via
  CPI), `close`. Claim status is stored in a bitmap, which keeps rent low.
- OTC: `list`, `cancel`, `buy`, with an atomic swap of the quote token and
  the beneficiary change.
- SDK helper that builds a Merkle tree from a CSV.
- **Done when:** a 10,000-wallet airdrop is simulated in tests and its cost
  documented.

### Phase 4: governance plugin
- `tidelock_voter`: `create_registrar`, `update_voter_weight_record`, voting
  power = locked + staked × multiplier.
- A demo DAO on devnet in Realms that uses the plugin, with one real proposal
  voted with locked tokens.
- **Done when:** the plugin works with Realms on devnet, with screenshots.

### Phase 5: SDK, dashboard and launch
- Codama client, SDK helpers, SDK tests against LiteSVM or localnet.
- Next.js dashboard (admin, investor, demo mode), designed to the same
  standard as the Ferrox UI.
- Deploy to Vercel. Publish the SDK to npm.
- **Done when:** a stranger can open the link, get demo tokens and claim,
  stake and vote within 2 minutes.

### Phase 6: security, polish and portfolio
- Verifiable builds; upgrade authority moved to a Squads multisig on devnet.
- **Security report** (`docs/SECURITY_REPORT.md`): threat model, invariants,
  fuzzing results, issues found and fixed, known limits.
- README with architecture diagram, compute-unit table, screenshots, a 2-minute
  demo video, and docs.
- Screenshots and the Upwork portfolio item; Upwork profile and overview
  updated.
- **Done when:** CI is fully green, the live demo works, and the portfolio is
  published.

---

## What you'll need to do (I can't do these for you)

- Create an empty GitHub repo (for example `MohammadMohid03/Tidelock`).
- Sign in to the devnet faucet with GitHub when we need SOL.
- **Vercel account** (free) for hosting. Phase 5.
- **npm account** (free) to publish the SDK. Phase 5; optional.
- Approve publishing steps: pushing, deploying, npm publish and the Upwork
  item.
- Optional: record the demo video (I'll write the script).

## Upwork bullets this should earn

- Built and deployed a Solana token launch suite (vesting, staking of locked
  tokens, Realms governance, Merkle airdrops, OTC transfers) with Token-2022
  support. Live on devnet.
- Shipped a TypeScript SDK on npm and a Next.js dashboard that creates
  thousands of vesting schedules from one CSV upload.
- Wrote an audit-style security report: threat model, invariant fuzzing,
  verifiable builds and a multisig upgrade authority.
