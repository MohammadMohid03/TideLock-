# Devnet deployments

Tidelock runs on **devnet only**. Deploys go through `scripts/deploy-devnet.sh`,
which refuses any other cluster.

| Program | Program ID | Status | Upgrade authority |
|---|---|---|---|
| `tidelock_vesting` | [`9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL`](https://explorer.solana.com/address/9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL?cluster=devnet) | Deployed (Phase 0, empty program) | Devnet deploy wallet; moves to a Squads multisig in Phase 6 |
| `tidelock_airdrop` | `CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw` | Not deployed yet (Phase 3) | — |
| `tidelock_voter` | `77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi` | Not deployed yet (Phase 4) | — |

## History

| Date | Program | Slot | Size | Transaction |
|---|---|---|---|---|
| 2026-12-19 | `tidelock_vesting` (Phase 0) | 534760488 | 49,856 bytes | [`3xrvdLqo…MmwsNub`](https://explorer.solana.com/tx/3xrvdLqouF9HGz7uvaNiaW5sspjJNiLGFYfqkGYYrAsiXWjWWt75KrzwMVn5ZAzuAVK1dgYewxEPSpdMrmMwsNub?cluster=devnet) |

## Verify

```bash
solana program show -u devnet 9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL
```

## Demo token (devnet)

| Item | Address |
|---|---|
| TIDE demo mint (SPL Token, 6 decimals) | [`57pd8pA3ZdaJ8fHsTyKr5Ss7YX2aemGoCRB7i3a5Wzqu`](https://explorer.solana.com/address/57pd8pA3ZdaJ8fHsTyKr5Ss7YX2aemGoCRB7i3a5Wzqu?cluster=devnet) |
| Faucet mint authority | `HiNAx1izgtgMiFTsVL5WpgdUfrDLVmBUUoopetWLTfzw` (key in `demo/`, gitignored; used by `/api/faucet`) |

Created 2026-12-19 (tx `8hkdXaSt7JbQnEoKrpggPGNumHssp198ehCAFviGqTVUGSs3kPFaV8rppbz3wFKghoPodC1kzbJDbZPnw9AN8dK`).
