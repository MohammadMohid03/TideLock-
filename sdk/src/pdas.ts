import {
  getAddressEncoder,
  getProgramDerivedAddress,
  getU64Encoder,
  type Address,
  type ProgramDerivedAddress,
} from '@solana/kit';
import { TIDELOCK_VESTING_PROGRAM_ADDRESS } from './generated/vesting/index.js';
import { TIDELOCK_AIRDROP_PROGRAM_ADDRESS } from './generated/airdrop/index.js';
import { TIDELOCK_VOTER_PROGRAM_ADDRESS } from './generated/voter/index.js';

const te = new TextEncoder();
const addr = (a: Address) => getAddressEncoder().encode(a);
const u64 = (n: bigint | number) => getU64Encoder().encode(BigInt(n));

function pda(program: Address, seeds: (Uint8Array | ReadonlyUint8Array)[]): Promise<ProgramDerivedAddress> {
  return getProgramDerivedAddress({ programAddress: program, seeds });
}
type ReadonlyUint8Array = ReturnType<typeof u64>;

/** Project PDA: one per (mint, creator). */
export const findProjectPda = (mint: Address, creator: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('project'), addr(mint), addr(creator)]);
export const findVaultPda = (project: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('vault'), addr(project)]);
/** Schedule PDA; `beneficiary` is the original beneficiary (seed key). */
export const findSchedulePda = (project: Address, beneficiary: Address, id: bigint | number) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('schedule'), addr(project), addr(beneficiary), u64(id)]);
export const findStakePoolPda = (project: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('stake_pool'), addr(project)]);
export const findRewardVaultPda = (project: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('reward_vault'), addr(project)]);
export const findStakePositionPda = (schedule: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('stake'), addr(schedule)]);
export const findListingPda = (schedule: Address) =>
  pda(TIDELOCK_VESTING_PROGRAM_ADDRESS, [te.encode('listing'), addr(schedule)]);

export const findDistributorPda = (admin: Address, mint: Address, id: bigint | number) =>
  pda(TIDELOCK_AIRDROP_PROGRAM_ADDRESS, [te.encode('distributor'), addr(admin), addr(mint), u64(id)]);
export const findDistributorVaultPda = (distributor: Address) =>
  pda(TIDELOCK_AIRDROP_PROGRAM_ADDRESS, [te.encode('distributor_vault'), addr(distributor)]);
export const findClaimBitmapPda = (distributor: Address) =>
  pda(TIDELOCK_AIRDROP_PROGRAM_ADDRESS, [te.encode('claims'), addr(distributor)]);

export const findRegistrarPda = (realm: Address, governingMint: Address) =>
  pda(TIDELOCK_VOTER_PROGRAM_ADDRESS, [te.encode('registrar'), addr(realm), addr(governingMint)]);
export const findVoterWeightRecordPda = (realm: Address, governingMint: Address, owner: Address) =>
  pda(TIDELOCK_VOTER_PROGRAM_ADDRESS, [
    te.encode('voter-weight-record'),
    addr(realm),
    addr(governingMint),
    addr(owner),
  ]);
