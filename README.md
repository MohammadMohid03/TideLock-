# Tidelock

**A token launch suite on Solana.** Team and investor vesting with clawback,
staking of tokens that are still locked, an OTC market for vesting positions,
Merkle airdrops that can pay out into vesting, and DAO voting power from locked
tokens. Three Anchor programs, a TypeScript SDK generated with Codama, and a
Next.js dashboard.

> **Devnet only.** Tidelock is unaudited portfolio software. It has never
> been deployed to mainnet and holds no real funds.

**Live demo:** [tidelock-sepia.vercel.app](https://tidelock-sepia.vercel.app) (devnet; set your wallet to Devnet and
get test tokens from the [faucet page](https://tidelock-sepia.vercel.app/faucet)).
**SDK on npm:** [`tidelock-sdk`](https://www.npmjs.com/package/tidelock-sdk) (`npm install tidelock-sdk @solana/kit`).

![Tidelock dashboard](docs/img/home.png)

## Features

| | |
|---|---|
| **Vesting** | Linear (cliff; per-second, daily or monthly steps) and milestone schedules (up to 8). Batch creation of up to 6 schedules per transaction. Schedules funded by another program via CPI. |
| **Clawback** | Revocable grants return the unvested part to a fixed treasury in one instruction, even while staked. Vested tokens always stay with the beneficiary. |
| **Staking of locked tokens** | Rewards accrue per second. Lock multipliers go up to 5×. Emission can never exceed what was deposited. |
| **OTC market** | Sell a vesting position for any SPL token. The buyer takes it over with identical terms. Price guard, self-purchase and reward-stranding checks. |
| **Merkle airdrops** | 1 bit per claimant: 10,000 wallets cost about 0.0055 SOL of rent (refundable). Claims are instant or go straight into a vesting schedule. |
| **Governance** | A Realms (SPL Governance) voter-weight plugin. Voting power = locked tokens + staked × multiplier. |
| **Token-2022** | Transfer-fee mints are measured, not assumed. Mints with a permanent delegate, transfer hook and other risky extensions are refused. |

## Architecture

```mermaid
flowchart LR
  subgraph Clients
    UI[Next.js dashboard<br/>Wallet Standard]
    SDK["tidelock-sdk<br/>Codama clients + helpers"]
  end
  subgraph Solana["Solana (devnet)"]
    V[tidelock_vesting<br/>projects · schedules · staking · OTC]
    A[tidelock_airdrop<br/>Merkle distributor]
    G[tidelock_voter<br/>Realms voter-weight plugin]
    R[(SPL Governance<br/>Realms)]
    T[(SPL Token /<br/>Token-2022)]
  end
  UI --> SDK
  SDK --> V & A & G
  A -- "CPI: create_funded_schedule<br/>(vesting claims)" --> V
  G -- "reads schedules +<br/>stake positions" --> V
  R -- "reads VoterWeightRecord" --> G
  V & A --> T
```

| Program | Purpose | Program ID (devnet) |
|---|---|---|
| `tidelock_vesting` | Projects, vault, schedules, clawback, staking, OTC | [`9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL`](https://explorer.solana.com/address/9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL?cluster=devnet) |
| `tidelock_airdrop` | Merkle distributor; claims pay out or vest via CPI | [`CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw`](https://explorer.solana.com/address/CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw?cluster=devnet) |
| `tidelock_voter` | SPL Governance voter-weight plugin | [`77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi`](https://explorer.solana.com/address/77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi?cluster=devnet) |

Deployment state and history: [docs/DEPLOYMENTS.md](docs/DEPLOYMENTS.md).

## Quality

| Check | What runs |
|---|---|
| Rust unit tests | Vesting math (with proptest), Merkle trees, realm layout: 11 tests |
| Integration tests | 49 LiteSVM tests against the compiled SBF programs: vesting, staking, OTC, airdrops (including all 10,000 wallets of a simulated airdrop claiming), voter |
| Stateful fuzzing | proptest generates random multi-user sequences of 16 actions and checks 6 accounting invariants after every step (48 cases locally, 300 in CI) |
| SDK | 16 vitest tests, including a Rust↔TypeScript Merkle test vector, plus an end-to-end launch on a real `solana-test-validator` |
| Lint | `rustfmt --check`, `clippy -D warnings`, `tsc --strict` |
| Compute units | Every instruction measured; all fit in the default budget ([docs/COMPUTE_UNITS.md](docs/COMPUTE_UNITS.md)) |

Security self-review with threat model, invariants and fixed findings:
[docs/SECURITY_REPORT.md](docs/SECURITY_REPORT.md).

| Instruction | CU |
|---|---:|
| `claim` (vesting) | 16,365 |
| `create_schedule` | 16,254 |
| `revoke` (settles and closes a stake) | 33,251 |
| airdrop `claim`, instant (14-hash proof) | ~17,335 |
| airdrop `claim` into vesting (CPI) | 50,314 |
| `update_voter_weight_record` | 10,813 |

## Repository

```
programs/   tidelock_vesting, tidelock_airdrop, tidelock_voter (Anchor 1.2)
tests/      LiteSVM integration tests, compute-unit report, invariant fuzzer
idl/        Anchor IDLs (input for Codama)
sdk/        tidelock-sdk: generated clients, vesting math, Merkle, CSV, PDAs
app/        Next.js 16 dashboard + demo faucet API
scripts/    build, test, lint, localnet, deploy, upgrade authority, clean (WSL/Linux)
docs/       deployments, compute units, airdrop costs, security, operations
```

## Quick start

Programs (WSL/Linux, Rust 1.100, Anchor 1.2.2, Agave 4.4):

```bash
scripts/build-programs.sh && scripts/test.sh
```

SDK and dashboard (Node 22):

```bash
npm install
npm run sdk:test
cp app/.env.example app/.env.local && npm run app:dev
```

Full local stack: `scripts/localnet.sh`, then point the app at
`http://127.0.0.1:8899`. See [docs/OPERATIONS.md](docs/OPERATIONS.md) for
deployment, verifiable builds and moving the upgrade authority to a Squads
multisig.

<p>
  <img src="docs/img/airdrop.png" width="49%" alt="Airdrop page" />
  <img src="docs/img/faucet.png" width="49%" alt="Demo faucet" />
</p>

## License

MIT
