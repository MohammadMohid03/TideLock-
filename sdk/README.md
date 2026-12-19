# tidelock-sdk

[![npm](https://img.shields.io/npm/v/tidelock-sdk)](https://www.npmjs.com/package/tidelock-sdk)

TypeScript SDK for [Tidelock](https://github.com/MohammadMohid03/TideLock-),
a Solana token launch suite: vesting with clawback, staking of locked
tokens, OTC sales of vesting positions, Merkle airdrops (instant or
vesting) and a Realms voter-weight plugin.

> **Devnet only.** The programs are unaudited portfolio software.

Built on [`@solana/kit`](https://github.com/anza-xyz/kit). Instruction
builders, account decoders, error codes and PDA helpers are generated with
[Codama](https://github.com/codama-idl/codama) from the Anchor IDLs, so they
always match the programs.

## Install

```sh
npm install tidelock-sdk @solana/kit
```

## What's inside

| Export | What it is |
|---|---|
| `vesting`, `airdrop`, `voter` | Generated clients: `getClaimInstructionAsync`, `fetchSchedule`, `getScheduleDecoder`, error enums… |
| `find*Pda` | Every PDA of the three programs |
| `vestedAt`, `claimable`, `vestingCurve`, `lockMultiplier`, `voterWeight` | Off-chain mirror of the on-chain math (bigint, no floats) |
| `MerkleTree`, `hashLeaf`, `verifyProof`, `airdropScheduleId` | Airdrop trees, byte-for-byte the same as the program (checked by a shared test vector) |
| `parseAirdropCsv`, `parseAmount`, `formatAmount` | CSV import with exact decimal handling and per-line errors |

## Example: claim vested tokens

```ts
import { createSolanaRpc, address } from '@solana/kit';
import { vesting, findProjectPda, findSchedulePda, claimable } from 'tidelock-sdk';

const rpc = createSolanaRpc('https://api.devnet.solana.com');
const [project] = await findProjectPda(mint, creator);
const [schedule] = await findSchedulePda(project, beneficiary, 1n);
const s = await vesting.fetchSchedule(rpc, schedule);
console.log('claimable now', claimable(termsOf(s.data), s.data.released, BigInt(Date.now() / 1000 | 0)));

const ix = await vesting.getClaimInstructionAsync({ beneficiary: signer, schedule, /* … */ });
```

## Example: build an airdrop

```ts
import { parseAirdropCsv, MerkleTree, toHex } from 'tidelock-sdk';

const { entries, errors, total } = parseAirdropCsv(csvText, 6);
const tree = new MerkleTree(entries);
console.log(toHex(tree.root), total, tree.proof(0).length);
```

## Develop

```sh
npm run generate   # re-run Codama after `anchor idl build` (repo idl/)
npm test           # vitest
npm run build      # dist/
```
