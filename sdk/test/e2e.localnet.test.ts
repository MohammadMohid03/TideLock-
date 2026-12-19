/**
 * End-to-end test of the SDK against a real validator running the three
 * programs (`scripts/localnet.sh`). Skipped unless TIDELOCK_E2E_RPC is set:
 *
 *   TIDELOCK_E2E_RPC=http://127.0.0.1:8899 npm test -w @tidelock/sdk
 *
 * On devnet, where faucet airdrops are rate limited, set TIDELOCK_E2E_FUNDER
 * to a keypair file; the test wallets are then funded by transfer from it.
 */
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import {
  AccountRole,
  appendTransactionMessageInstructions,
  createSolanaRpc,
  createKeyPairSignerFromBytes,
  createTransactionMessage,
  generateKeyPairSigner,
  getAddressEncoder,
  getBase64EncodedWireTransaction,
  getProgramDerivedAddress,
  getSignatureFromTransaction,
  getU32Encoder,
  getU64Encoder,
  lamports,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransactionMessageWithSigners,
  type Address,
  type Instruction,
  type KeyPairSigner,
} from '@solana/kit';
import {
  airdrop,
  airdropScheduleId,
  claimable,
  explainTransactionError,
  findClaimBitmapPda,
  findDistributorPda,
  findDistributorVaultPda,
  findProjectPda,
  findSchedulePda,
  findVaultPda,
  MerkleTree,
  vesting,
  TIDELOCK_VESTING_PROGRAM_ADDRESS,
} from '../src/index.js';

const RPC = process.env.TIDELOCK_E2E_RPC;
const FUNDER = process.env.TIDELOCK_E2E_FUNDER;
// Public devnet RPC rate limits aggressive polling.
const POLL_MS = RPC && /127\.0\.0\.1|localhost/.test(RPC) ? 500 : 2_000;
const sleep = (ms: number) => new Promise((r) => setTimeout(r, ms));
const TOKEN = 'TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA' as Address;
const ATA = 'ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL' as Address;
const SYSTEM = '11111111111111111111111111111111' as Address;
const M = 1_000_000n;

describe.skipIf(!RPC)('end-to-end (localnet or devnet)', () => {
  const rpc = createSolanaRpc(RPC ?? 'http://127.0.0.1:8899');

  async function send(payer: KeyPairSigner, ixs: Instruction[]) {
    const { value: blockhash } = await rpc.getLatestBlockhash().send();
    const tx = await signTransactionMessageWithSigners(
      pipe(
        createTransactionMessage({ version: 0 }),
        (m) => setTransactionMessageFeePayerSigner(payer, m),
        (m) => setTransactionMessageLifetimeUsingBlockhash(blockhash, m),
        (m) => appendTransactionMessageInstructions(ixs, m),
      ),
    );
    try {
      await rpc.sendTransaction(getBase64EncodedWireTransaction(tx), { encoding: 'base64' }).send();
    } catch (e) {
      throw new Error(explainTransactionError(e));
    }
    const sig = getSignatureFromTransaction(tx);
    for (let i = 0; i < 60; i++) {
      await sleep(POLL_MS);
      let st;
      try {
        st = (await rpc.getSignatureStatuses([sig]).send()).value[0];
      } catch (e) {
        if (String(e).includes('429')) continue;
        throw e;
      }
      if (st?.err) throw new Error(JSON.stringify(st.err, (_, v) => (typeof v === 'bigint' ? Number(v) : v)));
      if (st?.confirmationStatus === 'confirmed' || st?.confirmationStatus === 'finalized') return sig;
    }
    throw new Error('not confirmed');
  }

  let funder: KeyPairSigner | undefined;
  async function funded(sol: bigint) {
    const k = await generateKeyPairSigner();
    if (FUNDER) {
      funder ??= await createKeyPairSignerFromBytes(new Uint8Array(JSON.parse(readFileSync(FUNDER, 'utf8')) as number[]));
      const from = funder;
      await send(from, [
        {
          programAddress: SYSTEM,
          accounts: [
            { address: from.address, role: AccountRole.WRITABLE_SIGNER, signer: from } as never,
            { address: k.address, role: AccountRole.WRITABLE },
          ],
          data: new Uint8Array([...getU32Encoder().encode(2), ...getU64Encoder().encode(sol)]),
        },
      ]);
      return k;
    }
    const sig = await rpc.requestAirdrop(k.address, lamports(10_000_000_000n)).send();
    for (let i = 0; i < 60; i++) {
      const st = (await rpc.getSignatureStatuses([sig]).send()).value[0];
      if (st?.confirmationStatus === 'confirmed' || st?.confirmationStatus === 'finalized') return k;
      await sleep(POLL_MS);
    }
    throw new Error('airdrop failed');
  }

  const ata = async (owner: Address, mint: Address) =>
    (
      await getProgramDerivedAddress({
        programAddress: ATA,
        seeds: [getAddressEncoder().encode(owner), getAddressEncoder().encode(TOKEN), getAddressEncoder().encode(mint)],
      })
    )[0];

  const createAta = (payer: KeyPairSigner, account: Address, owner: Address, mint: Address): Instruction => ({
    programAddress: ATA,
    accounts: [
      { address: payer.address, role: AccountRole.WRITABLE_SIGNER, signer: payer } as never,
      { address: account, role: AccountRole.WRITABLE },
      { address: owner, role: AccountRole.READONLY },
      { address: mint, role: AccountRole.READONLY },
      { address: SYSTEM, role: AccountRole.READONLY },
      { address: TOKEN, role: AccountRole.READONLY },
    ],
    data: new Uint8Array([1]),
  });

  const balance = async (a: Address) => BigInt((await rpc.getTokenAccountBalance(a).send()).value.amount);

  it('runs a launch: project, schedules, claims, airdrops', { timeout: 600_000 }, async () => {
    const admin = await funded(300_000_000n);
    const alice = await funded(50_000_000n);
    const bob = await funded(50_000_000n);

    // Mint with 6 decimals, 1M tokens to the admin.
    const mint = await generateKeyPairSigner();
    const rent = await rpc.getMinimumBalanceForRentExemption(82n).send();
    const adminAta = await ata(admin.address, mint.address);
    await send(admin, [
      {
        programAddress: SYSTEM,
        accounts: [
          { address: admin.address, role: AccountRole.WRITABLE_SIGNER, signer: admin } as never,
          { address: mint.address, role: AccountRole.WRITABLE_SIGNER, signer: mint } as never,
        ],
        data: new Uint8Array([...getU32Encoder().encode(0), ...getU64Encoder().encode(rent), ...getU64Encoder().encode(82n), ...getAddressEncoder().encode(TOKEN)]),
      },
      {
        programAddress: TOKEN,
        accounts: [{ address: mint.address, role: AccountRole.WRITABLE }],
        data: new Uint8Array([20, 6, ...getAddressEncoder().encode(admin.address), 0]),
      },
      createAta(admin, adminAta, admin.address, mint.address),
      {
        programAddress: TOKEN,
        accounts: [
          { address: mint.address, role: AccountRole.WRITABLE },
          { address: adminAta, role: AccountRole.WRITABLE },
          { address: admin.address, role: AccountRole.READONLY_SIGNER, signer: admin } as never,
        ],
        data: new Uint8Array([7, ...getU64Encoder().encode(1_000_000n * M)]),
      },
    ]);

    // Project + vault funding.
    const [project] = await findProjectPda(mint.address, admin.address);
    const [vault] = await findVaultPda(project);
    await send(admin, [
      await vesting.getCreateProjectInstructionAsync({ payer: admin, admin, mint: mint.address, treasury: adminAta }),
      vesting.getFundVaultInstruction({ funder: admin, project, mint: mint.address, vault, source: adminAta, amount: 500_000n * M }),
    ]);
    expect((await vesting.fetchProject(rpc, project)).data.unallocated).toBe(500_000n * M);

    // A linear schedule for Alice that started 100 s ago.
    const now = BigInt(Math.floor(Date.now() / 1000));
    const [schedule] = await findSchedulePda(project, alice.address, 1n);
    await send(admin, [
      vesting.getCreateScheduleInstruction({
        payer: admin,
        admin,
        project,
        schedule,
        args: {
          beneficiary: alice.address,
          id: 1n,
          total: 1_000n * M,
          kind: vesting.ScheduleKind.Linear,
          startTs: now - 1_000n,
          cliffTs: now - 1_000n,
          endTs: now + 9_000n,
          periodSecs: 0n,
          milestones: [],
          revocable: true,
        },
      }),
    ]);
    const s = (await vesting.fetchSchedule(rpc, schedule)).data;
    expect(s.beneficiary).toBe(alice.address);
    const expected = claimable(
      { kind: 'linear', total: s.total, startTs: s.startTs, cliffTs: s.cliffTs, endTs: s.endTs, periodSecs: s.periodSecs },
      0n,
      now,
    );
    expect(expected).toBeGreaterThan(90n * M);

    const aliceAta = await ata(alice.address, mint.address);
    await send(alice, [
      createAta(alice, aliceAta, alice.address, mint.address),
      vesting.getClaimInstruction({ beneficiary: alice, project, schedule, mint: mint.address, vault, destination: aliceAta }),
    ]);
    const got = await balance(aliceAta);
    expect(got).toBeGreaterThanOrEqual(expected);
    expect(got).toBeLessThan(200n * M);

    // Batch creation (remaining accounts) of two schedules.
    const batch = [bob.address, alice.address].map((b, i) => ({
      beneficiary: b,
      id: BigInt(2 + i),
      total: 10n * M,
      kind: vesting.ScheduleKind.Milestones,
      startTs: 0n,
      cliffTs: 0n,
      endTs: 0n,
      periodSecs: 0n,
      milestones: [{ ts: now + 50_000n, bps: 10_000 }],
      revocable: false,
    }));
    const pdas = await Promise.all(batch.map(async (a) => (await findSchedulePda(project, a.beneficiary, a.id))[0]));
    const ix = vesting.getCreateSchedulesInstruction({ payer: admin, admin, project, args: batch });
    await send(admin, [{ ...ix, accounts: [...ix.accounts, ...pdas.map((a) => ({ address: a, role: AccountRole.WRITABLE }))] }]);
    expect((await vesting.fetchProject(rpc, project)).data.schedulesCreated).toBe(3n);

    // Instant airdrop.
    const tree = new MerkleTree([
      { claimant: alice.address, amount: 50n * M },
      { claimant: bob.address, amount: 70n * M },
    ]);
    const [d1] = await findDistributorPda(admin.address, mint.address, 1n);
    await send(admin, [
      await airdrop.getCreateDistributorInstructionAsync({
        admin,
        mint: mint.address,
        source: adminAta,
        id: 1n,
        merkleRoot: tree.root,
        maxTotal: tree.total,
        maxClaims: 2,
        closeTs: now + 86_400n,
        vesting: null,
      }),
    ]);
    const bobAta = await ata(bob.address, mint.address);
    await send(bob, [
      createAta(bob, bobAta, bob.address, mint.address),
      airdrop.getClaimInstruction({
        claimant: bob,
        distributor: d1,
        bitmap: (await findClaimBitmapPda(d1))[0],
        mint: mint.address,
        vault: (await findDistributorVaultPda(d1))[0],
        destination: bobAta,
        index: 1n,
        amount: 70n * M,
        proof: tree.proof(1),
      }),
    ]);
    expect(await balance(bobAta)).toBe(70n * M);

    // Vesting airdrop: the claim creates a schedule through CPI.
    const [d2] = await findDistributorPda(admin.address, mint.address, 2n);
    await send(admin, [
      await airdrop.getCreateDistributorInstructionAsync({
        admin,
        mint: mint.address,
        source: adminAta,
        vestingProject: project,
        id: 2n,
        merkleRoot: tree.root,
        maxTotal: tree.total,
        maxClaims: 2,
        closeTs: now + 86_400n,
        vesting: { startTs: now, cliffTs: now, endTs: now + 86_400n, periodSecs: 0n },
      }),
    ]);
    const [vs] = await findSchedulePda(project, alice.address, airdropScheduleId(d2, 0n));
    await send(alice, [
      airdrop.getClaimInstruction({
        claimant: alice,
        distributor: d2,
        bitmap: (await findClaimBitmapPda(d2))[0],
        mint: mint.address,
        vault: (await findDistributorVaultPda(d2))[0],
        vestingProgram: TIDELOCK_VESTING_PROGRAM_ADDRESS,
        vestingProject: project,
        vestingVault: vault,
        schedule: vs,
        index: 0n,
        amount: 50n * M,
        proof: tree.proof(0),
      }),
    ]);
    const viaAirdrop = (await vesting.fetchSchedule(rpc, vs)).data;
    expect(viaAirdrop.total).toBe(50n * M);
    expect(viaAirdrop.beneficiary).toBe(alice.address);

    // A double claim fails with a readable error.
    await expect(
      send(bob, [
        airdrop.getClaimInstruction({
          claimant: bob,
          distributor: d1,
          bitmap: (await findClaimBitmapPda(d1))[0],
          mint: mint.address,
          vault: (await findDistributorVaultPda(d1))[0],
          destination: bobAta,
          index: 1n,
          amount: 70n * M,
          proof: tree.proof(1),
        }),
      ]),
    ).rejects.toThrow(/AlreadyClaimed/);
  });
});
