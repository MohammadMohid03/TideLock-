# Devnet deployments

Tidelock runs on **devnet only**. Deploys go through `scripts/deploy-devnet.sh`,
which refuses any other cluster.

| Program | Program ID | Status | Upgrade authority |
|---|---|---|---|
| `tidelock_vesting` | [`9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL`](https://explorer.solana.com/address/9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL?cluster=devnet) | Deployed (full program, Phases 1–2) | Devnet deploy wallet `4yyv…VQBt` |
| `tidelock_airdrop` | [`CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw`](https://explorer.solana.com/address/CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw?cluster=devnet) | Deployed (Phase 3) | Devnet deploy wallet |
| `tidelock_voter` | [`77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi`](https://explorer.solana.com/address/77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi?cluster=devnet) | Deployed (Phase 4) | Devnet deploy wallet |

The upgrade authority moves to a Squads multisig with
`scripts/set-upgrade-authority.sh` (see [OPERATIONS.md](OPERATIONS.md)).

## History

| Date | Program | Slot | Size | Transaction |
|---|---|---|---|---|
| 2026-12-19 | `tidelock_vesting` (Phase 0) | 534760488 | 49,856 bytes | [`3xrvdLqo…MmwsNub`](https://explorer.solana.com/tx/3xrvdLqouF9HGz7uvaNiaW5sspjJNiLGFYfqkGYYrAsiXWjWWt75KrzwMVn5ZAzuAVK1dgYewxEPSpdMrmMwsNub?cluster=devnet) |
| 2026-12-19 | `tidelock_airdrop` | 534858536 | 254,176 bytes | [`2Zw6zRsY…EAZqSxr`](https://explorer.solana.com/tx/2Zw6zRsYUFYYLfqJMBKEVBG63Y45acbQTPTYF81Ju6XGcbDAjaAgeLASQprdfv4xqKbZjcgx818RHdBB2EAZqSxr?cluster=devnet) |
| 2026-12-19 | `tidelock_voter` | 534858626 | 184,056 bytes | [`3HnB2cra…TT1HWrU`](https://explorer.solana.com/tx/3HnB2crab7sE8bJ9AUbHthcHLr9hbzTBzq4483FwFJM7oyrwZe5D7SoeSaiax1V7LTyMMNKGeHc1TmtHrTT1HWrU?cluster=devnet) |
| 2026-12-19 | `tidelock_vesting` (upgrade to full program) | 534858728 | 425,528 bytes | [`3np2yJan…eM4n9Qt`](https://explorer.solana.com/tx/3np2yJancT41txpCpNsMCAcHVVu2G3VFUhjTu2dckw7CcVQgL8faehcVF8TZgGXc2whb21y1e3C6wy7x2eM4n9Qt?cluster=devnet) |

The three deploys cost 2.10 SOL in total (wallet 9.67 → 7.57 SOL); no
buffer accounts were left behind (`solana program show --buffers -u devnet`
lists none).

## Verify

```bash
solana program show -u devnet 9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL
solana program show -u devnet CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw
solana program show -u devnet 77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi
```

The SDK end-to-end test runs the whole launch flow against these programs
(project, vault funding, linear and batch schedules, a claim, an instant
airdrop, a vesting airdrop that creates a schedule through CPI, and a
rejected double claim). It passed on devnet on 2026-12-19:

```bash
TIDELOCK_E2E_RPC=https://api.devnet.solana.com \
TIDELOCK_E2E_FUNDER=~/.config/solana/tidelock-devnet.json \
  npm test -w tidelock-sdk
```

The funder pays about 0.4 SOL per run to fund throwaway test wallets.

## Dashboard

| Item | Value |
|---|---|
| Production URL | [tidelock-sepia.vercel.app](https://tidelock-sepia.vercel.app) |
| Host | Vercel project `tidelock`, Root Directory `app`, deploys on every push to `main` |
| Environment | `NEXT_PUBLIC_RPC_URL` (devnet), `NEXT_PUBLIC_CLUSTER=devnet`, `NEXT_PUBLIC_DEMO_MINT`, `DEMO_FAUCET_SECRET` (sensitive) |

First deployed 2026-12-19 from commit `4a0fb11`. The live `/api/faucet`
minted 10,000 TIDE to a test address (tx
[`4iUtpRfc…8L9Drvb`](https://explorer.solana.com/tx/4iUtpRfcCH8rsXZWz7Xhw9TvsRTo86YWNia7JM6YU7p2zJJ9ogF9zqaGCD8cq7dDVANe615oiyYPKZJmX8L9Drvb?cluster=devnet)).
The faucet authority pays about 0.002 SOL of rent per new token account; it
holds about 1.2 devnet SOL.

## SDK package

| Item | Value |
|---|---|
| npm | [`tidelock-sdk`](https://www.npmjs.com/package/tidelock-sdk) 0.1.0, published 2026-12-19 |
| Publish | `npm publish -w tidelock-sdk --access public` from the repo root (`prepublishOnly` builds `dist/`; npm asks for 2FA) |

A fresh install from the registry was checked: it imports, builds a Merkle
tree and exposes the generated instruction builders.

## Demo token (devnet)

| Item | Address |
|---|---|
| TIDE demo mint (SPL Token, 6 decimals) | [`57pd8pA3ZdaJ8fHsTyKr5Ss7YX2aemGoCRB7i3a5Wzqu`](https://explorer.solana.com/address/57pd8pA3ZdaJ8fHsTyKr5Ss7YX2aemGoCRB7i3a5Wzqu?cluster=devnet) |
| Faucet mint authority | `HiNAx1izgtgMiFTsVL5WpgdUfrDLVmBUUoopetWLTfzw` (key in `demo/`, gitignored; used by `/api/faucet`) |

Created 2026-12-19 (tx `8hkdXaSt7JbQnEoKrpggPGNumHssp198ehCAFviGqTVUGSs3kPFaV8rppbz3wFKghoPodC1kzbJDbZPnw9AN8dK`).
