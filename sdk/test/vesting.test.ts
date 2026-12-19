import { describe, expect, it } from 'vitest';
import {
  claimable,
  linearVested,
  lockMultiplier,
  milestonesVested,
  validateLinear,
  validateMilestones,
  vestedAt,
  vestingCurve,
  voterWeight,
  type ScheduleTerms,
} from '../src/vesting.js';

const DAY = 86_400n;
const T0 = 1_700_000_000n;

describe('vesting math (mirrors math.rs)', () => {
  it('linear with cliff and period', () => {
    const v = (now: bigint) => linearVested(1_000n, T0, T0 + 10n * DAY, T0 + 100n * DAY, DAY, now);
    expect(v(T0)).toBe(0n);
    expect(v(T0 + 10n * DAY - 1n)).toBe(0n);
    expect(v(T0 + 10n * DAY)).toBe(100n);
    expect(v(T0 + 55n * DAY + 3_600n)).toBe(550n); // rounded down to whole periods
    expect(v(T0 + 100n * DAY)).toBe(1_000n);
    expect(v(T0 + 500n * DAY)).toBe(1_000n);
  });

  it('milestones step up', () => {
    const ms = [
      { ts: T0 + DAY, bps: 2_500 },
      { ts: T0 + 2n * DAY, bps: 10_000 },
    ];
    expect(validateMilestones(ms)).toBe(true);
    expect(milestonesVested(400n, ms, T0)).toBe(0n);
    expect(milestonesVested(400n, ms, T0 + DAY)).toBe(100n);
    expect(milestonesVested(400n, ms, T0 + 3n * DAY)).toBe(400n);
    expect(validateMilestones([{ ts: T0, bps: 5_000 }])).toBe(false);
    expect(validateMilestones([{ ts: T0, bps: 10_000 }, { ts: T0, bps: 10_000 }])).toBe(false);
  });

  it('validation matches the program', () => {
    expect(validateLinear(T0, T0, T0 + DAY, 0n)).toBe(true);
    expect(validateLinear(T0, T0 + 2n * DAY, T0 + DAY, 0n)).toBe(false);
    expect(validateLinear(T0, T0, T0, 0n)).toBe(false);
    expect(validateLinear(T0, T0, T0 + DAY, DAY + 1n)).toBe(false);
  });

  it('claimable respects released, revoke and stake', () => {
    const t: ScheduleTerms = { kind: 'linear', total: 1_000n, startTs: T0, cliffTs: T0, endTs: T0 + 100n * DAY, periodSecs: 0n };
    expect(claimable(t, 100n, T0 + 50n * DAY)).toBe(400n);
    expect(claimable(t, 0n, T0 + 90n * DAY, T0 + 20n * DAY)).toBe(200n);
    expect(claimable(t, 0n, T0 + 100n * DAY, undefined, 300n)).toBe(700n);
    expect(vestedAt(t, T0 + 25n * DAY)).toBe(250n);
  });

  it('curve is monotonic and ends at total', () => {
    const t: ScheduleTerms = {
      kind: 'milestones',
      total: 100n,
      milestones: [
        { ts: T0 + 10n, bps: 5_000 },
        { ts: T0 + 20n, bps: 10_000 },
      ],
    };
    const c = vestingCurve(t, T0, T0 + 30n, 16);
    for (let i = 1; i < c.length; i++) expect(c[i]!.vested >= c[i - 1]!.vested).toBe(true);
    expect(c[c.length - 1]!.vested).toBe(100n);
  });

  it('lock multiplier and voter weight', () => {
    const year = 365n * DAY;
    expect(lockMultiplier(0n, year, 30_000)).toBe(10_000);
    expect(lockMultiplier(year / 2n, year, 30_000)).toBe(20_000);
    expect(lockMultiplier(2n * year, year, 30_000)).toBe(30_000);
    expect(lockMultiplier(year, 0n, 30_000)).toBe(10_000);
    // Same numbers as tests/tests/voter.rs: 1000 remaining, 400 staked at 3x.
    expect(voterWeight(1_000n, 400n, 30_000)).toBe(1_800n);
  });
});
