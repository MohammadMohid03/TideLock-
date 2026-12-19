# Tidelock security self-review

> **Status: unaudited. Devnet only.** This report covers the review I did while building the code.
> It is not a third-party audit. Do not put real value behind these programs without one.

Scope: `tidelock_vesting`, `tidelock_airdrop`, `tidelock_voter` at the commit that adds this file.
Toolchain: Anchor 1.2.2, Agave 4.4.2, Rust 1.100.

## 1. What is protected

| Asset | Where it lives | Who may move it |
|---|---|---|
| Unallocated project tokens | project vault (PDA token account) | admin: `withdraw_unallocated`, `create_schedule*` |
| Tokens owed to beneficiaries | same vault, tracked as `obligated` | the beneficiary (`claim`), the admin only for unvested revocable amounts (`revoke` → treasury) |
| Staking rewards | reward vault (PDA) | stakers, pro rata. Emission is capped by what was funded |
| Airdrop tokens | distributor vault (PDA) | listed claimants with a valid proof; the admin only after `close_ts` |
| Governance weight | `VoterWeightRecord` | recomputed from on-chain state only |

## 2. Invariants (checked by the fuzzer after every step)

`tests/tests/fuzz_invariants.rs` generates random sequences of every user and admin action, with classic and Token-2022 transfer-fee mints. It runs them against the compiled SBF programs in LiteSVM and asserts the following after **every** instruction:

1. `vault balance == unallocated + Σ(total − released − clawed_back)`. Exact equality for classic mints, `≥` for fee mints.
2. For every schedule: `released ≤ vested(now) ≤ total` and `staked ≤ remaining`.
3. Rewards: `paid ≤ emitted ≤ funded`, and the reward vault holds `funded − paid`.
4. A revoked schedule has no stake and no listing that can still settle.
5. An OTC sale changes only `beneficiary`. Amounts, dates, kind, revocability and the PDA stay the same.
6. Total supply is conserved across wallets, vaults and treasury (classic mints).

48 cases run on every `cargo test` and 300 in CI. The last long run (300 cases) was clean.

## 3. Threats considered, and the defence for each

### Vesting
| Threat | Defence |
|---|---|
| Admin drains tokens owed to beneficiaries | `withdraw_unallocated` can only touch `unallocated`. Revoke can only take `total − vested(revoke time)` of *revocable* schedules, and only into the fixed `treasury`. |
| Admin changes terms after the fact | Schedules have no update instruction. Terms are immutable. |
| Admin key loss or theft | Two-step admin transfer (`update_admin` → `accept_admin`). Recommended: a Squads multisig as admin and as program upgrade authority (see §6). |
| Mint that can move vault tokens (permanent delegate) or run code on transfer (hook) | `token::check_mint` allowlists Token-2022 extensions and refuses `PermanentDelegate`, `TransferHook`, `ConfidentialTransfer`, `NonTransferable`, `DefaultAccountState` and the like. |
| Transfer-fee mints under-funding the vault | Every deposit is measured (vault balance before and after) and only the received amount is credited. |
| Freeze authority on the mint | Recorded (`freeze_authority_set`) and shown to users. The program cannot prevent a freeze. Documented risk. |
| Wrong accounts (other project's vault, other mint) | `has_one` / seeds on every account. Vault and treasury are bound to the project. Token program checked against the project. |
| Schedule address collisions after an OTC sale | Schedule PDA seeds use `seed_key` (the *original* beneficiary) plus `id`, so a sold schedule keeps its address and a new one cannot collide with it. |
| Rent griefing on schedule creation (pre-funded PDA) | `create_pda` handles PDAs that already hold lamports (transfer / allocate / assign) instead of failing. |
| Overflow and rounding | All math is checked or done in `u128`. Vesting rounds down, so the program never releases more than is vested. |

### Staking
| Threat | Defence |
|---|---|
| Emitting rewards that were never deposited | `update_pool` caps emission at `funded − emitted`. |
| Double counting staked tokens as claimable | `claimable = min(vested, total − staked) − released`. |
| Reward theft through an OTC sale | `buy` refuses while the stake position holds stake or unpaid rewards (the seller must collect first). A position left behind is reusable by the buyer only when empty. |
| Clawback of staked tokens leaving dangling weight | `revoke` takes the stake accounts (all or none). It settles and pays rewards, reweighs to 0 and closes the position in the same instruction. |
| Multiplier abuse | Multiplier is capped at 5× (`MAX_MULTIPLIER_BPS`) and the lock end can never move earlier. |

### OTC
| Threat | Defence |
|---|---|
| Seller front-runs a price change | Buyer passes `expected_price`. A mismatch fails. |
| Paying a stranger instead of the seller | `seller_quote` must be owned by the listing's seller, with the listing's quote mint. |
| Selling a schedule that is staked, revoked or expired | Refused in `list` and `buy`. A revoke after listing makes `buy` fail. |
| Self-purchase wash trades | Refused (`SelfPurchase`). |

### Airdrop
| Threat | Defence |
|---|---|
| Forged or reused proofs | Leaf = `sha256(0x00 ‖ index ‖ claimant ‖ amount)`. Node = `sha256(0x01 ‖ sorted pair)`. Domain separation blocks second-preimage tricks, and the claimant is bound in the leaf. |
| Double claims | One bit per index in a bitmap PDA, set before any transfer. |
| Claims exceeding the deposit | `total_claimed + amount ≤ funded` (funded is measured). |
| Admin pulls tokens early | `close_distributor` only after `close_ts`, which is fixed at creation. |
| Vesting claim into the wrong project or schedule | The distributor stores the vesting project. The CPI is signed by the distributor PDA. The schedule id is derived from `(distributor, index)` and the vesting program checks the PDA. |

### Voter plugin
| Threat | Defence |
|---|---|
| Counting the same schedule twice | Input accounts must be strictly ascending (no duplicates). |
| Counting someone else's tokens | Each schedule must belong to the registrar's project and to the record's owner. Each stake position must match a schedule passed in and its amount. |
| Fake accounts | Owner must be `tidelock_vesting`, and the discriminator is checked before decoding. |
| Stale weight | `voter_weight_expiry = current slot`. Clients refresh in the same transaction as the vote. |
| Registrar hijack | Only the realm authority (read from the realm account owned by the governance program) can create the registrar, and only for the realm's community or council mint. |

## 4. Findings fixed during development

| # | Severity | Finding | Fix |
|---|---|---|---|
| F-1 | High | An OTC buy of a schedule with unpaid staking rewards would strand those rewards (the seller could no longer claim them) | `buy` requires an empty stake position (`ScheduleStaked`) |
| F-2 | High | Revoke of a staked schedule left weight in the pool, diluting other stakers forever | Revoke settles and reweighs to zero, and closes the position |
| F-3 | Medium | Optional `close =` constraint on an absent account aborted revoke (Anchor error 2020) | Manual close only when the accounts are present |
| F-4 | Medium | Transfer-fee mints: crediting the sent amount over-stated the vault | Measured deposits everywhere (`deposit_measured`) |
| F-5 | Medium | Reward emission could exceed funding between top-ups | Emission capped at `funded − emitted` |
| F-6 | Low | Pre-funded schedule PDA (someone sends lamports first) made `create_schedule` fail | `create_pda` path for pre-funded accounts |
| F-7 | Low | Airdrop bitmap read through an `unsafe` cast | Replaced with `bytemuck`. No `unsafe` remains |

## 5. Known limitations and accepted risks

- **Unaudited.** Logic was reviewed and fuzzed by the author only.
- **Centralised upgrade authority** until it is moved to a multisig (§6).
- **Freeze authority**: a mint with a freeze authority can freeze the vault. This is recorded and shown, not prevented.
- **Lock carried over on OTC**: a buyer who reuses an empty stake position must lock at least until the previous owner's lock end.
- **Voter plugin** reads at most 20 input accounts per update (transaction size). Holders with more schedules can only count the largest ones.
- **Realm parsing** is a minimal reader of the RealmV2 layout instead of the `spl-governance` crate (its dependency tree conflicts with Solana 3.x crates). Unit-tested round trip. Only the fields needed are read.
- **Demo faucet** rate-limits in memory per serverless instance. It is a devnet convenience, not a security boundary.

## 6. Operational hardening

- **Upgrade authority → Squads v4 multisig** (devnet): `scripts/set-upgrade-authority.sh <program> <squads-vault>`. The transfer is one-way, so it runs last.
- **Verifiable builds**: `solana-verify build` reproduces the `.so` in Docker. The hash can be compared with the on-chain program (`solana-verify get-program-hash`). The steps are in `docs/OPERATIONS.md`.
- **CI** runs fmt, clippy (`-D warnings`), all LiteSVM tests, 300 fuzz cases, an SDK end-to-end run on a real validator, and the dashboard build on every push.
