//! Phase 2: staking locked tokens, the reward accumulator, lock multipliers
//! and clawback of staked schedules.

mod common;

use common::*;
use solana_signer::Signer;

const M: u64 = 1_000_000;
const YEAR: u64 = 365 * DAY as u64;

/// Project with a pool paying `rate` per second, 2× at a one-year lock.
fn setup(rate: u64, rewards: u64) -> Env {
    let mut env = Env::new();
    ok(env.init_pool(rate, YEAR, 20_000));
    if rewards > 0 {
        ok(env.fund_rewards(rewards));
    }
    env
}

#[test]
fn init_pool_validates_and_needs_admin() {
    let mut env = Env::new();
    assert_err(env.init_pool(1, YEAR, 9_999), "InvalidStakeSettings");
    assert_err(env.init_pool(1, YEAR, 50_001), "InvalidStakeSettings");
    // Non-admin.
    let mallory = env.user(0);
    let mut ix = common::build(
        tidelock_vesting::ID,
        &tidelock_vesting::accounts::InitStakePool {
            payer: env.payer.pubkey(),
            admin: mallory.key(),
            project: env.project,
            mint: env.mint,
            stake_pool: stake_pool_pda(&env.project),
            reward_vault: reward_vault_pda(&env.project),
            token_program: env.token_program,
            system_program: anchor_lang::system_program::ID,
        },
        &tidelock_vesting::instruction::InitStakePool {
            reward_rate: 1,
            max_lock_secs: 1,
            max_multiplier_bps: 10_000,
        },
    );
    ix.accounts[1].is_signer = true;
    assert_err(env.send(&[ix], &[&mallory.kp]), "ConstraintHasOne");
    ok(env.init_pool(1, YEAR, 20_000));
    let pool = env.pool();
    assert_eq!(pool.max_multiplier_bps, 20_000);
    assert_eq!(pool.reward_rate, 1);
}

#[test]
fn single_staker_earns_the_rate() {
    let mut env = setup(10, 100_000 * M);
    let alice = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        1_000 * M,
        T0,
        T0,
        T0 + 400 * DAY,
        false,
    ));
    ok(env.stake(&alice, &s, 500 * M, 0));
    assert_eq!(env.schedule(&s).staked, 500 * M);
    let pos = env.position(&s);
    assert_eq!((pos.amount, pos.multiplier_bps), (500 * M, 10_000));

    env.warp(T0 + 1_000);
    ok(env.claim_rewards(&alice, &s));
    // 10 per second for 1,000 seconds (rounded down at most 1 unit).
    let got = env.balance(&alice.ata);
    assert!((9_999..=10_000).contains(&got), "got {got}");
    env.check_invariants(&[s]);
}

#[test]
fn rewards_split_by_weight_with_lock_multiplier() {
    let mut env = setup(1_000, 100_000 * M);
    let alice = env.user(0);
    let bob = env.user(0);
    let sa = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    let sb = env.schedule_for(linear(
        bob.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    // Alice locks for a year: 2× weight. Bob: no lock, 1×.
    ok(env.stake(&alice, &sa, 100 * M, YEAR));
    ok(env.stake(&bob, &sb, 100 * M, 0));
    assert_eq!(env.position(&sa).multiplier_bps, 20_000);
    env.warp(T0 + 3_000);
    ok(env.claim_rewards(&alice, &sa));
    ok(env.claim_rewards(&bob, &sb));
    let (a, b) = (env.balance(&alice.ata), env.balance(&bob.ata));
    // 3,000,000 reward units split 2:1.
    assert!((1_999_998..=2_000_000).contains(&a), "alice {a}");
    assert!((999_998..=1_000_000).contains(&b), "bob {b}");
    env.check_invariants(&[sa, sb]);
}

#[test]
fn emission_stops_when_funding_runs_out() {
    let mut env = setup(1_000, 50_000);
    let alice = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    ok(env.stake(&alice, &s, 100 * M, 0));
    env.warp(T0 + 10_000); // would be 10,000,000 at the rate
    ok(env.claim_rewards(&alice, &s));
    let got = env.balance(&alice.ata);
    assert!((49_999..=50_000).contains(&got), "got {got}");
    let pool = env.pool();
    assert!(pool.rewards_emitted <= pool.rewards_funded);
    env.warp(T0 + 20_000);
    assert_err(env.claim_rewards(&alice, &s), "NothingToClaim");
    // Topping up restarts emission from now on.
    ok(env.fund_rewards(10_000));
    env.warp(T0 + 20_005);
    ok(env.claim_rewards(&alice, &s));
    assert!(env.balance(&alice.ata) > got);
    env.check_invariants(&[s]);
}

#[test]
fn no_rewards_accrue_while_nobody_stakes() {
    let mut env = setup(1_000, 1_000_000);
    let alice = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    env.warp(T0 + 500);
    ok(env.stake(&alice, &s, M, 0));
    env.warp(T0 + 600);
    ok(env.claim_rewards(&alice, &s));
    // Only the 100 seconds since staking count.
    assert_eq!(env.balance(&alice.ata), 100_000);
    assert_eq!(env.pool().rewards_emitted, 100_000);
}

#[test]
fn rate_change_settles_first() {
    let mut env = setup(100, 1_000_000_000);
    let alice = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    ok(env.stake(&alice, &s, M, 0));
    env.warp(T0 + 100);
    ok(env.set_rate(1_000));
    env.warp(T0 + 200);
    ok(env.claim_rewards(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 100 * 100 + 1_000 * 100);
}

#[test]
fn stake_limits_and_locks() {
    let mut env = setup(1, 1_000);
    let alice = env.user(0);
    let bob = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        false,
    ));

    assert_err(env.stake(&alice, &s, 0, 0), "ZeroAmount");
    assert_err(env.stake(&alice, &s, 101 * M, 0), "InsufficientStakeable");
    // Someone else cannot stake Alice's schedule.
    let ix = env.stake_ix(&bob.key(), &s, M, 0);
    assert_err(env.send(&[ix], &[&bob.kp]), "ConstraintHasOne");

    ok(env.stake(&alice, &s, 60 * M, 10 * DAY as u64));
    assert_err(
        env.stake(&alice, &s, 41 * M, 10 * DAY as u64),
        "InsufficientStakeable",
    );
    // A top-up cannot shorten the lock.
    env.warp(T0 + DAY);
    assert_err(env.stake(&alice, &s, M, 0), "LockShortened");
    ok(env.stake(&alice, &s, M, 9 * DAY as u64));

    // Locked: cannot unstake yet.
    assert_err(env.unstake(&alice, &s, M), "StakeLocked");
    env.warp(T0 + 10 * DAY);
    assert_err(env.unstake(&alice, &s, 62 * M), "InsufficientStaked");
    let ix = env.unstake_ix(&bob.key(), &s, M);
    assert_err(env.send(&[ix], &[&bob.kp]), "ConstraintHasOne");
    ok(env.unstake(&alice, &s, 61 * M));
    assert_eq!(env.schedule(&s).staked, 0);
    assert_eq!(env.pool().total_staked, 0);
    assert_eq!(env.pool().total_weight, 0);
    env.check_invariants(&[s]);
}

#[test]
fn staked_tokens_cannot_be_claimed() {
    let mut env = setup(1, 1_000);
    let alice = env.user(0);
    let s = env.schedule_for(linear(alice.key(), 1, 100 * M, T0, T0, T0 + 100, false));
    ok(env.stake(&alice, &s, 80 * M, 0));
    env.warp(T0 + 100); // fully vested
    ok(env.claim(&alice, &s));
    // Only the unstaked 20 come out.
    assert_eq!(env.balance(&alice.ata), 20 * M);
    assert_err(env.claim(&alice, &s), "NothingToClaim");
    ok(env.unstake(&alice, &s, 80 * M));
    ok(env.claim(&alice, &s));
    assert!(env.balance(&alice.ata) >= 100 * M);
    env.check_invariants(&[s]);
}

#[test]
fn revoke_settles_and_closes_the_stake() {
    let mut env = setup(1_000, 100_000 * M);
    let alice = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        1_000 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        true,
    ));
    ok(env.stake(&alice, &s, 900 * M, YEAR));
    env.warp(T0 + 10 * DAY);

    // The stake must be passed in, and must be the real one.
    assert_err(env.revoke(&s), "StakeAccountsRequired");
    let admin = env.admin.insecure_clone();
    let bob = env.user(0);
    let ix = env.revoke_ix(&admin.pubkey(), &s, Some((&bob.key(), &bob.ata)));
    assert_err(env.send(&[ix], &[&admin]), "StakeAccountsRequired");
    let ix = env.revoke_ix(&admin.pubkey(), &s, Some((&alice.key(), &alice.ata)));
    let meta = ok(env.send(&[ix], &[&admin]));
    println!("revoke with stake: {} CU", meta.compute_units_consumed);

    // Earned rewards (10 days at 1,000/s) went to Alice; the lock did not
    // protect the unvested tokens.
    let rewards = env.balance(&alice.ata);
    assert!(
        (863_999_000..=864_000_000).contains(&rewards),
        "rewards {rewards}"
    );
    let sched = env.schedule(&s);
    assert_eq!(sched.staked, 0);
    assert_eq!(sched.clawed_back, 900 * M);
    assert!(!exists(&env.svm, &stake_pda(&s)));
    let pool = env.pool();
    assert_eq!((pool.total_staked, pool.total_weight), (0, 0));
    env.check_invariants(&[s]);

    // The vested 100 remain claimable; staking a revoked schedule fails.
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata) - rewards, 100 * M);
    assert_err(env.stake(&alice, &s, 1, 0), "AlreadyRevoked");
}

#[test]
fn claim_rewards_constraints() {
    let mut env = setup(1_000, 1_000_000);
    let alice = env.user(0);
    let bob = env.user(0);
    let s = env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        false,
    ));
    ok(env.stake(&alice, &s, M, 0));
    env.warp(T0 + 10);
    let ix = env.claim_rewards_ix(&bob.key(), &s, &bob.ata);
    assert_err(env.send(&[ix], &[&bob.kp]), "ConstraintHasOne");
    // Wrong reward vault.
    let mut ix = env.claim_rewards_ix(&alice.key(), &s, &alice.ata);
    ix.accounts[6].pubkey = env.vault;
    assert_err(env.send(&[ix], &[&alice.kp]), "ConstraintHasOne");
    ok(env.claim_rewards(&alice, &s));
    assert_err(env.claim_rewards(&alice, &s), "NothingToClaim");
}
