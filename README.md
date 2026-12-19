# Tidelock

A token launch and vesting suite on Solana: vesting schedules, staking of
locked tokens, Realms governance, Merkle airdrops and OTC transfers of
vesting positions, with a TypeScript SDK and a live dashboard.

> **Devnet only.** Tidelock has never been deployed to mainnet and holds no
> real funds.

**Status:** Phases 1–5 complete: programs (vesting, staking, airdrops, OTC,
Realms voter plugin), TypeScript SDK and dashboard. Hardening and docs follow. See [PLAN.md](PLAN.md) and
[docs/DEPLOYMENTS.md](docs/DEPLOYMENTS.md).

## Programs

| Program | Purpose | Program ID |
|---|---|---|
| `tidelock_vesting` | Projects, vault, vesting schedules, staking, clawback, OTC | [`9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL`](https://explorer.solana.com/address/9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL?cluster=devnet) (deployed) |
| `tidelock_airdrop` | Merkle distributor; claims pay out or vest via CPI | `CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw` |
| `tidelock_voter` | SPL Governance (Realms) voter-weight plugin | `77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi` |

## Layout

```
programs/   Anchor programs (Rust)
tests/      LiteSVM integration tests
sdk/        TypeScript SDK (Codama)          — Phase 5
app/        Next.js dashboard (Vercel)       — Phase 5
scripts/    build, test, lint, deploy, clean (run inside WSL/Linux)
docs/       deployments; security report later
```

## Toolchain

Rust 1.100.1, Anchor 1.2.2 (`solana-v4` crates), Agave 4.4.2, LiteSVM 0.18.

## Develop

Run inside WSL/Linux from the repository root:

```bash
scripts/build-programs.sh   # cargo build-sbf -> target/deploy/*.so
scripts/test.sh             # builds, then cargo test --workspace
scripts/lint.sh             # cargo fmt --check + clippy -D warnings
scripts/deploy-devnet.sh tidelock_vesting   # devnet only
scripts/clean.sh            # remove build output to free disk space
```

Program keypairs live in `keys/` (gitignored) and are never committed.
