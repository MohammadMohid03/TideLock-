# Compute units

Measured in LiteSVM against the release build (`opt-level = "s"`, LTO) by
`tests/tests/compute_units.rs`, which also fails if any single-schedule
instruction goes above 60,000 CU. Regenerate with:

```bash
cargo test -p tidelock-tests --test compute_units -- --nocapture
```

Classic SPL Token mint, 6 decimals. Token-2022 adds roughly 1,500–3,000 CU
per token transfer.

## tidelock_vesting

| Instruction | Compute units |
|---|---:|
| `create_project` | 29,837 |
| `fund_vault` | 11,595 |
| `create_schedule` | 16,254 |
| `create_schedule` (3 milestones) | 17,519 |
| `create_schedules` (batch of 6, total) | 61,769 |
| `create_schedules` (per schedule) | 10,294 |
| `create_funded_schedule` | 23,226 |
| `claim` | 16,365 |
| `fund_rewards` | 12,724 |
| `stake` (first, creates the position) | 18,116 |
| `stake` (top up) | 15,177 |
| `claim_rewards` | 18,553 |
| `unstake` | 13,937 |
| `revoke` | 17,232 |
| `revoke` (settles and closes a stake) | 33,251 |
| `list` | 22,116 |
| `buy` | 17,226 |
| `cancel_listing` | 6,203 |
| `close_schedule` | 3,746 |

Every instruction fits comfortably in the default 200,000 CU budget, so
clients do not need a compute-budget instruction. A batch of 6 schedules is
limited by transaction size (1,232 bytes), not compute.

## tidelock_airdrop

| Instruction | Compute units |
|---|---:|
| `claim` (instant, 14-hash proof) | 17,320–17,376 |
| `claim` (vesting, CPI into `create_funded_schedule`) | 50,314 |

## tidelock_voter

| Instruction | Compute units |
|---|---:|
| `update_voter_weight_record` (2 schedules + 1 stake) | 10,813 |
