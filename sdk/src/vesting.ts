/**
 * Off-chain mirror of `programs/tidelock_vesting/src/math.rs`. All amounts
 * are bigint base units; timestamps are unix seconds.
 */

export const BPS = 10_000n;
export const MAX_MILESTONES = 8;
export const REWARD_PRECISION = 1_000_000_000_000n;

export interface MilestoneInput {
  ts: bigint;
  bps: number;
}

export type ScheduleTerms =
  | { kind: 'linear'; total: bigint; startTs: bigint; cliffTs: bigint; endTs: bigint; periodSecs: bigint }
  | { kind: 'milestones'; total: bigint; milestones: MilestoneInput[] };

const absDiff = (a: bigint, b: bigint) => (a > b ? a - b : b - a);

export function validateLinear(start: bigint, cliff: bigint, end: bigint, period: bigint): boolean {
  if (!(start <= cliff && cliff <= end && start < end)) return false;
  return period >= 0n && period <= absDiff(end, start);
}

export function validateMilestones(ms: MilestoneInput[]): boolean {
  if (ms.length === 0 || ms.length > MAX_MILESTONES) return false;
  for (let i = 1; i < ms.length; i++) {
    const [a, b] = [ms[i - 1]!, ms[i]!];
    if (b.ts <= a.ts || b.bps < a.bps) return false;
  }
  return ms.every((m) => m.bps >= 0 && BigInt(m.bps) <= BPS) && BigInt(ms[ms.length - 1]!.bps) === BPS;
}

export function linearVested(total: bigint, start: bigint, cliff: bigint, end: bigint, period: bigint, now: bigint): bigint {
  if (now < cliff || now <= start) return 0n;
  if (now >= end) return total;
  let elapsed = absDiff(now, start);
  if (period > 1n) elapsed -= elapsed % period;
  return (total * elapsed) / absDiff(end, start);
}

export function milestonesVested(total: bigint, ms: MilestoneInput[], now: bigint): bigint {
  let bps = 0n;
  for (let i = ms.length - 1; i >= 0; i--) {
    if (ms[i]!.ts <= now) {
      bps = BigInt(ms[i]!.bps);
      break;
    }
  }
  return (total * bps) / BPS;
}

/** Amount vested at `now` (before any clawback). */
export function vestedAt(t: ScheduleTerms, now: bigint): bigint {
  return t.kind === 'linear'
    ? linearVested(t.total, t.startTs, t.cliffTs, t.endTs, t.periodSecs, now)
    : milestonesVested(t.total, t.milestones, now);
}

/** Claimable now, given what was already released (and an optional revoke time). */
export function claimable(t: ScheduleTerms, released: bigint, now: bigint, revokedAt?: bigint, staked = 0n): bigint {
  const at = revokedAt !== undefined && revokedAt < now ? revokedAt : now;
  const vested = vestedAt(t, at);
  const free = t.total - staked;
  const cap = vested < free ? vested : free;
  return cap > released ? cap - released : 0n;
}

/** Points of the vesting curve, for charts. */
export function vestingCurve(t: ScheduleTerms, from: bigint, to: bigint, points = 64): { ts: bigint; vested: bigint }[] {
  const out: { ts: bigint; vested: bigint }[] = [];
  const span = to > from ? to - from : 1n;
  const n = BigInt(Math.max(points - 1, 1));
  for (let i = 0n; i <= n; i++) {
    const ts = from + (span * i) / n;
    out.push({ ts, vested: vestedAt(t, ts) });
  }
  if (t.kind === 'milestones') {
    for (const m of t.milestones) {
      if (m.ts > from && m.ts < to) out.push({ ts: m.ts - 1n, vested: vestedAt(t, m.ts - 1n) }, { ts: m.ts, vested: vestedAt(t, m.ts) });
    }
    out.sort((a, b) => (a.ts < b.ts ? -1 : a.ts > b.ts ? 1 : 0));
  }
  return out;
}

/** Stake multiplier (bps) for a lock, as the program computes it. */
export function lockMultiplier(lockSecs: bigint, maxLockSecs: bigint, maxMultiplierBps: number): number {
  const max = BigInt(maxMultiplierBps);
  if (maxLockSecs === 0n || max <= BPS) return Number(BPS);
  const lock = lockSecs < maxLockSecs ? lockSecs : maxLockSecs;
  return Number(BPS + ((max - BPS) * lock) / maxLockSecs);
}

/** Governance weight of one schedule (unstaked remaining + staked × multiplier). */
export function voterWeight(remaining: bigint, staked: bigint, multiplierBps: number): bigint {
  const unstaked = remaining > staked ? remaining - staked : 0n;
  return unstaked + (staked * BigInt(multiplierBps)) / BPS;
}
