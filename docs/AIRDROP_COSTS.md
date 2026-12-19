# Airdrop cost: 10,000 wallets

Simulated end to end in `tests/tests/airdrop.rs::ten_thousand_wallet_airdrop`:
a distributor for 10,000 leaves is created and funded, then **every one of
the 10,000 wallets claims** with its Merkle proof against the real SBF
program in LiteSVM.

| Item | Result |
|---|---|
| Claim-status bitmap | 1,290 bytes (40-byte header + 1 bit per leaf) |
| Rent to set up (distributor + bitmap + vault) | 5,520,800 lamports ≈ **0.0055 SOL**, refunded by `close_distributor` |
| Proof length | 14 hashes (448 bytes; fits easily in a transaction) |
| Instant claim | 17,320–17,376 CU (avg 17,335) |
| Vesting claim (CPI into `tidelock_vesting`) | 50,314 CU |
| Fee per claim | 5,000 lamports, paid by the claimer |
| Vesting claim schedule rent | ≈ 0.003 SOL (304-byte account), paid by the claimer |

## Why a bitmap

The common alternative is one "claim receipt" PDA per claimant. At roughly
0.001 SOL of rent each that is about **10 SOL locked** for 10,000 claims,
against 0.009 SOL for the bitmap. The bitmap also makes double claims
impossible without any extra account lookups.

Limits: up to 80,000 claims per distributor (the bitmap must stay under the
10 KB account-creation limit for CPI). Larger drops use several
distributors.

## Security notes

- Leaves are `sha256(0x00 ‖ index ‖ claimant ‖ amount)` and nodes
  `sha256(0x01 ‖ sorted pair)`: the domain prefixes block second-preimage
  tricks with internal nodes, and the claimant's key is in the leaf, so a
  proof cannot be replayed by someone else.
- `total_claimed` can never exceed what actually arrived in the vault
  (measured, so Token-2022 transfer fees are accounted for).
- The admin can only recover unclaimed tokens after `close_ts`, which is
  fixed at creation.
