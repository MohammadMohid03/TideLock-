//! Pure vesting and reward arithmetic, kept free of account types so it can
//! be property-tested on the host. Integer math only, u128 intermediates,
//! and every division rounds down (in the protocol's favor).

use anchor_lang::prelude::*;

/// Basis points in 100 %.
pub const BPS: u64 = 10_000;
/// Most milestones a schedule may have.
pub const MAX_MILESTONES: usize = 8;
/// Fixed-point scale of `acc_reward_per_share`.
pub const REWARD_PRECISION: u128 = 1_000_000_000_000;

/// One unlock step: by `ts`, `bps` of the total (cumulative) is vested.
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Milestone {
    pub ts: i64,
    pub bps: u16,
}

/// How a schedule unlocks.
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScheduleKind {
    /// Nothing before `cliff_ts`; then linear from `start_ts` to `end_ts`,
    /// in steps of `period_secs` (0 = continuous). `cliff_ts == end_ts` is a
    /// pure cliff.
    Linear,
    /// Step unlocks at fixed timestamps.
    Milestones,
}

/// Validates a linear curve.
pub fn validate_linear(start: i64, cliff: i64, end: i64, period: u64) -> bool {
    if !(start <= cliff && cliff <= end && start < end) {
        return false;
    }
    let span = end.abs_diff(start);
    period <= span
}

/// Validates milestones: 1..=8 entries, strictly increasing timestamps,
/// non-decreasing cumulative bps, the last at exactly 100 %.
pub fn validate_milestones(ms: &[Milestone]) -> bool {
    if ms.is_empty() || ms.len() > MAX_MILESTONES {
        return false;
    }
    for w in ms.windows(2) {
        if w[1].ts <= w[0].ts || w[1].bps < w[0].bps {
            return false;
        }
    }
    ms.iter().all(|m| u64::from(m.bps) <= BPS) && ms.last().map(|m| u64::from(m.bps)) == Some(BPS)
}

/// Amount of `total` vested at `now` on a linear curve (validated inputs).
pub fn linear_vested(total: u64, start: i64, cliff: i64, end: i64, period: u64, now: i64) -> u64 {
    if now < cliff || now <= start {
        return 0;
    }
    if now >= end {
        return total;
    }
    let mut elapsed = now.abs_diff(start);
    if period > 1 {
        elapsed -= elapsed % period;
    }
    let span = end.abs_diff(start);
    // elapsed < span, so the result is < total and fits in u64.
    let v = u128::from(total) * u128::from(elapsed) / u128::from(span);
    u64::try_from(v).unwrap_or(total)
}

/// Amount of `total` vested at `now` from milestones (validated inputs).
pub fn milestones_vested(total: u64, ms: &[Milestone], now: i64) -> u64 {
    let bps = ms
        .iter()
        .rev()
        .find(|m| m.ts <= now)
        .map_or(0, |m| u64::from(m.bps));
    let v = u128::from(total) * u128::from(bps) / u128::from(BPS);
    u64::try_from(v).unwrap_or(total)
}

/// Weight of a stake: `amount × multiplier_bps / 10_000`.
pub fn weighted(amount: u64, multiplier_bps: u16) -> u128 {
    u128::from(amount) * u128::from(multiplier_bps) / u128::from(BPS)
}

/// Lock multiplier for a lock of `lock_secs`: linear from 1.0× at no lock
/// to `max_multiplier_bps` at `max_lock_secs` (and capped there).
pub fn lock_multiplier(lock_secs: u64, max_lock_secs: u64, max_multiplier_bps: u16) -> u16 {
    if max_lock_secs == 0 || u64::from(max_multiplier_bps) <= BPS {
        return BPS as u16;
    }
    let lock = lock_secs.min(max_lock_secs);
    let extra = (u64::from(max_multiplier_bps) - BPS) * lock / max_lock_secs;
    u16::try_from(BPS + extra).unwrap_or(max_multiplier_bps)
}

/// Rewards owed to a position: `weight × acc / PRECISION − debt`.
/// Returns `None` on overflow or if the debt exceeds the accrued amount.
pub fn pending_rewards(weight: u128, acc_per_share: u128, debt: u128) -> Option<u64> {
    let accrued = weight.checked_mul(acc_per_share)? / REWARD_PRECISION;
    u64::try_from(accrued.checked_sub(debt)?).ok()
}

/// Reward debt for a position with `weight` at the current accumulator.
pub fn reward_debt(weight: u128, acc_per_share: u128) -> Option<u128> {
    Some(weight.checked_mul(acc_per_share)? / REWARD_PRECISION)
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn linear_edges() {
        assert_eq!(linear_vested(1000, 0, 0, 100, 0, -5), 0);
        assert_eq!(linear_vested(1000, 0, 0, 100, 0, 0), 0);
        assert_eq!(linear_vested(1000, 0, 0, 100, 0, 50), 500);
        assert_eq!(linear_vested(1000, 0, 0, 100, 0, 100), 1000);
        // Cliff at 40: nothing before, then the linear amount.
        assert_eq!(linear_vested(1000, 0, 40, 100, 0, 39), 0);
        assert_eq!(linear_vested(1000, 0, 40, 100, 0, 40), 400);
        // Pure cliff.
        assert_eq!(linear_vested(1000, 0, 100, 100, 0, 99), 0);
        assert_eq!(linear_vested(1000, 0, 100, 100, 0, 100), 1000);
        // Monthly-style steps of 30.
        assert_eq!(linear_vested(900, 0, 0, 90, 30, 59), 300);
        assert_eq!(linear_vested(900, 0, 0, 90, 30, 60), 600);
    }

    #[test]
    fn rounding_favors_protocol() {
        // 1 token over 3 seconds: 0 at t=1 and t=2 (rounded down).
        assert_eq!(linear_vested(1, 0, 0, 3, 0, 1), 0);
        assert_eq!(linear_vested(1, 0, 0, 3, 0, 2), 0);
        assert_eq!(linear_vested(10, 0, 0, 3, 0, 1), 3);
    }

    #[test]
    fn milestones() {
        let ms = [
            Milestone { ts: 10, bps: 2500 },
            Milestone { ts: 20, bps: 2500 },
            Milestone {
                ts: 30,
                bps: 10_000,
            },
        ];
        assert!(validate_milestones(&ms));
        assert_eq!(milestones_vested(1000, &ms, 9), 0);
        assert_eq!(milestones_vested(1000, &ms, 10), 250);
        assert_eq!(milestones_vested(1000, &ms, 29), 250);
        assert_eq!(milestones_vested(1000, &ms, 30), 1000);
        assert!(!validate_milestones(&[]));
        assert!(!validate_milestones(&[Milestone { ts: 1, bps: 9999 }]));
        assert!(!validate_milestones(&[
            Milestone { ts: 5, bps: 100 },
            Milestone { ts: 5, bps: 10_000 }
        ]));
        assert!(!validate_milestones(&[
            Milestone { ts: 5, bps: 500 },
            Milestone { ts: 6, bps: 100 },
            Milestone { ts: 7, bps: 10_000 }
        ]));
    }

    #[test]
    fn validate_linear_rules() {
        assert!(validate_linear(0, 0, 10, 0));
        assert!(validate_linear(0, 10, 10, 10));
        assert!(!validate_linear(10, 10, 10, 0));
        assert!(!validate_linear(0, 11, 10, 0));
        assert!(!validate_linear(5, 4, 10, 0));
        assert!(!validate_linear(0, 0, 10, 11));
    }

    #[test]
    fn multiplier() {
        assert_eq!(lock_multiplier(0, 100, 20_000), 10_000);
        assert_eq!(lock_multiplier(50, 100, 20_000), 15_000);
        assert_eq!(lock_multiplier(500, 100, 20_000), 20_000);
        assert_eq!(lock_multiplier(50, 0, 20_000), 10_000);
    }

    fn linear_case() -> impl Strategy<Value = (u64, i64, i64, i64, u64)> {
        (
            any::<u64>(),
            -1_000_000_000i64..4_000_000_000,
            1i64..400_000_000,
            0u64..=10_000,
        )
            .prop_flat_map(|(total, start, span, cliff_frac)| {
                let end = start + span;
                let cliff = start + (i128::from(span) * i128::from(cliff_frac) / 10_000) as i64;
                (
                    Just(total),
                    Just(start),
                    Just(cliff),
                    Just(end),
                    0..=span as u64,
                )
            })
    }

    proptest! {
        #[test]
        fn linear_bounded_and_monotone(
            (total, start, cliff, end, period) in linear_case(),
            a in -2_000_000_000i64..5_000_000_000,
            b in -2_000_000_000i64..5_000_000_000,
        ) {
            prop_assume!(validate_linear(start, cliff, end, period));
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let v_lo = linear_vested(total, start, cliff, end, period, lo);
            let v_hi = linear_vested(total, start, cliff, end, period, hi);
            prop_assert!(v_lo <= v_hi);
            prop_assert!(v_hi <= total);
            prop_assert_eq!(linear_vested(total, start, cliff, end, period, end), total);
            // Never more than the exact (real-valued) linear amount.
            if hi > start && hi < end {
                let exact = u128::from(total) * u128::from(hi.abs_diff(start)) / u128::from(end.abs_diff(start));
                prop_assert!(u128::from(v_hi) <= exact);
            }
        }

        #[test]
        fn milestones_bounded_and_monotone(
            total in any::<u64>(),
            steps in proptest::collection::vec((1i64..1_000_000, 0u16..=10_000), 1..=8),
            a in -10i64..10_000_000,
            b in -10i64..10_000_000,
        ) {
            let mut ts = 0i64;
            let mut bps: Vec<u16> = steps.iter().map(|s| s.1).collect();
            bps.sort_unstable();
            if let Some(last) = bps.last_mut() { *last = 10_000; }
            let ms: Vec<Milestone> = steps.iter().zip(bps).map(|((dt, _), b)| { ts += dt; Milestone { ts, bps: b } }).collect();
            prop_assert!(validate_milestones(&ms));
            let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
            let v_lo = milestones_vested(total, &ms, lo);
            let v_hi = milestones_vested(total, &ms, hi);
            prop_assert!(v_lo <= v_hi && v_hi <= total);
            prop_assert_eq!(milestones_vested(total, &ms, ts), total);
        }

        #[test]
        fn rewards_never_exceed_share(
            weights in proptest::collection::vec(1u64..1_000_000_000_000, 1..10),
            reward in 0u64..1_000_000_000_000_000,
        ) {
            // Distribute `reward` once across positions and check the sum.
            let total: u128 = weights.iter().map(|w| u128::from(*w)).sum();
            let acc = u128::from(reward) * REWARD_PRECISION / total;
            let paid: u128 = weights
                .iter()
                .map(|w| u128::from(pending_rewards(u128::from(*w), acc, 0).unwrap_or(u64::MAX)))
                .sum();
            prop_assert!(paid <= u128::from(reward));
        }
    }
}
