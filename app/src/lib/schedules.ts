import { getBase58Decoder, type Address } from '@solana/kit';
import { vesting, TIDELOCK_VESTING_PROGRAM_ADDRESS, type ScheduleTerms } from '@tidelock/sdk';
import { rpc } from './solana';

export type ScheduleAccount = { address: Address; data: vesting.Schedule };

const b58 = getBase58Decoder();

export function termsOf(s: vesting.Schedule): ScheduleTerms {
  return s.kind === vesting.ScheduleKind.Linear
    ? { kind: 'linear', total: s.total, startTs: s.startTs, cliffTs: s.cliffTs, endTs: s.endTs, periodSecs: s.periodSecs }
    : { kind: 'milestones', total: s.total, milestones: s.milestones };
}

/** Schedules by a field at a fixed offset (8 discriminator + 32 project = beneficiary at 40). */
async function schedulesWhere(offset: number, value: Address): Promise<ScheduleAccount[]> {
  const res = await rpc
    .getProgramAccounts(TIDELOCK_VESTING_PROGRAM_ADDRESS, {
      encoding: 'base64',
      filters: [
        { memcmp: { offset: 0n, bytes: b58.decode(vesting.getScheduleDiscriminatorBytes()) as never, encoding: 'base58' } },
        { memcmp: { offset: BigInt(offset), bytes: value as never, encoding: 'base58' } },
      ],
    })
    .send();
  const dec = vesting.getScheduleDecoder();
  return res.map((r) => ({
    address: r.pubkey,
    data: dec.decode(Uint8Array.from(atob(r.account.data[0] as string), (c) => c.charCodeAt(0))),
  }));
}

export const schedulesOfBeneficiary = (owner: Address) => schedulesWhere(40, owner);
export const schedulesOfProject = (project: Address) => schedulesWhere(8, project);

export async function projectsOfAdmin(admin: Address) {
  const res = await rpc
    .getProgramAccounts(TIDELOCK_VESTING_PROGRAM_ADDRESS, {
      encoding: 'base64',
      filters: [
        { memcmp: { offset: 0n, bytes: b58.decode(vesting.getProjectDiscriminatorBytes()) as never, encoding: 'base58' } },
        { memcmp: { offset: 8n, bytes: admin as never, encoding: 'base58' } },
      ],
    })
    .send();
  const dec = vesting.getProjectDecoder();
  return res.map((r) => ({
    address: r.pubkey,
    data: dec.decode(Uint8Array.from(atob(r.account.data[0] as string), (c) => c.charCodeAt(0))),
  }));
}
