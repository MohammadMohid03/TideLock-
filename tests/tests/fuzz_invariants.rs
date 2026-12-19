//! Stateful invariant fuzzing against the real SBF program in LiteSVM.
//!
//! proptest generates random sequences of vesting, staking and OTC actions
//! with random arguments (most of them invalid on purpose) and random clock
//! jumps. After every step the invariants from PLAN.md must hold:
//!
//! - vault balance ≥ unallocated + Σ (total − released − clawed back), with
//!   exact equality for mints without transfer fees;
//! - `released ≤ vested(now) ≤ total − clawed_back` for every schedule;
//! - rewards paid ≤ rewards emitted ≤ rewards funded, and the reward vault
//!   holds at least funded − paid;
//! - a revoked schedule has no active stake;
//! - an OTC sale leaves the schedule's terms unchanged;
//! - tokens are conserved: nothing is created or destroyed.
//!
//! Cases: `TIDELOCK_FUZZ_CASES` (default 48); each runs up to 60 actions.

mod common;

use anchor_lang::prelude::Pubkey;
use common::*;
use proptest::prelude::*;
use proptest::test_runner::{Config, TestRunner};
use solana_signer::Signer;

const M: u64 = 1_000_000;

#[derive(Clone, Debug)]
enum Action {
    Fund(u64),
    Withdraw(u64),
    Create {
        user: usize,
        total: u64,
        start: i64,
        cliff_pct: u8,
        span: i64,
        revocable: bool,
        milestones: bool,
    },
    Claim(usize),
    Revoke(usize),
    Warp(i64),
    InitPool {
        rate: u64,
        max_mult: u16,
    },
    FundRewards(u64),
    SetRate(u64),
    Stake {
        sched: usize,
        pct: u8,
        lock: u64,
    },
    Unstake {
        sched: usize,
        pct: u8,
    },
    ClaimRewards(usize),
    List {
        sched: usize,
        price: u64,
    },
    Buy {
        sched: usize,
        buyer: usize,
    },
    Cancel(usize),
    Close(usize),
}

fn action() -> impl Strategy<Value = Action> {
    prop_oneof![
        5 => (1u64..5_000).prop_map(|a| Action::Fund(a * M)),
        1 => (0u64..3_000).prop_map(|a| Action::Withdraw(a * M)),
        6 => (0usize..4, 1u64..2_000, -50i64..50, 0u8..=100, 1i64..200, any::<bool>(), any::<bool>())
            .prop_map(|(user, total, start, cliff_pct, span, revocable, milestones)| Action::Create {
                user, total: total * M, start: start * DAY, cliff_pct, span: span * DAY, revocable, milestones,
            }),
        4 => (0usize..16).prop_map(Action::Claim),
        2 => (0usize..16).prop_map(Action::Revoke),
        4 => (0i64..60 * DAY).prop_map(Action::Warp),
        1 => (0u64..10_000, 10_000u16..=50_000).prop_map(|(rate, max_mult)| Action::InitPool { rate, max_mult }),
        2 => (1u64..2_000).prop_map(|a| Action::FundRewards(a * M)),
        1 => (0u64..10_000).prop_map(Action::SetRate),
        4 => (0usize..16, 0u8..=110, 0u64..400 * DAY as u64).prop_map(|(sched, pct, lock)| Action::Stake { sched, pct, lock }),
        3 => (0usize..16, 0u8..=110).prop_map(|(sched, pct)| Action::Unstake { sched, pct }),
        3 => (0usize..16).prop_map(Action::ClaimRewards),
        4 => (0usize..16, 1u64..1_000).prop_map(|(sched, price)| Action::List { sched, price: price * M }),
        6 => (0usize..16, 0usize..4).prop_map(|(sched, buyer)| Action::Buy { sched, buyer }),
        1 => (0usize..16).prop_map(Action::Cancel),
        1 => (0usize..16).prop_map(Action::Close),
    ]
}

struct Harness {
    env: Env,
    users: Vec<User>,
    quote_mint: Pubkey,
    quote: Vec<Pubkey>,
    schedules: Vec<Pubkey>,
    next_id: u64,
    fee: bool,
}

impl Harness {
    fn new(fee: bool, pool_rate: u64) -> Self {
        let mut env = if fee {
            Env::with_mint(TOKEN_2022, &[MintExt::TransferFeeBps(50)])
        } else {
            Env::new()
        };
        let users: Vec<User> = (0..4).map(|_| env.user(0)).collect();
        let payer = env.payer.insecure_clone();
        let quote_auth = solana_keypair::Keypair::new();
        let quote_mint = create_mint(&mut env.svm, &payer, &quote_auth.pubkey(), SPL_TOKEN, &[]);
        let quote: Vec<Pubkey> = users
            .iter()
            .map(|u| {
                let a = create_token_account(&mut env.svm, &payer, &quote_mint, &u.key());
                mint_to(
                    &mut env.svm,
                    &payer,
                    &quote_mint,
                    &a,
                    &quote_auth,
                    1_000_000 * M,
                );
                a
            })
            .collect();
        if pool_rate > 0 {
            let _ = env.init_pool(pool_rate, 365 * DAY as u64, 20_000);
            let _ = env.fund_rewards(1_000 * M);
        }
        Self {
            env,
            users,
            quote_mint,
            quote,
            schedules: Vec::new(),
            next_id: 0,
            fee,
        }
    }

    fn sched(&self, i: usize) -> Option<Pubkey> {
        if self.schedules.is_empty() {
            None
        } else {
            Some(self.schedules[i % self.schedules.len()])
        }
    }

    fn owner_of(&self, s: &Pubkey) -> Option<usize> {
        if !exists(&self.env.svm, s) {
            return None;
        }
        let b = self.env.schedule(s).beneficiary;
        self.users.iter().position(|u| u.key() == b)
    }

    fn total_tokens(&self) -> u128 {
        let e = &self.env;
        let mut accts = vec![e.vault, e.treasury, e.admin_ata];
        accts.extend(self.users.iter().map(|u| u.ata));
        if exists(&e.svm, &reward_vault_pda(&e.project)) {
            accts.push(reward_vault_pda(&e.project));
        }
        accts.iter().map(|a| u128::from(e.balance(a))).sum()
    }

    fn run(&mut self, a: &Action) {
        let env = &mut self.env;
        let admin = env.admin.insecure_clone();
        match a.clone() {
            Action::Fund(x) => {
                let ix = env.fund_ix(&admin.pubkey(), &env.admin_ata, x);
                let _ = env.send(&[ix], &[&admin]);
            }
            Action::Withdraw(x) => {
                let ix = env.withdraw_ix(&admin.pubkey(), &env.admin_ata, x);
                let _ = env.send(&[ix], &[&admin]);
            }
            Action::Create {
                user,
                total,
                start,
                cliff_pct,
                span,
                revocable,
                milestones,
            } => {
                let now = env.now();
                let start = now + start;
                let end = start + span;
                let b = self.users[user].key();
                let id = self.next_id;
                self.next_id += 1;
                let args = if milestones {
                    let mid = start + span / 2;
                    common::milestones(
                        b,
                        id,
                        total,
                        &[(mid, u16::from(cliff_pct) * 100), (end, 10_000)],
                        revocable,
                    )
                } else {
                    let cliff = start + span * i64::from(cliff_pct) / 100;
                    linear(b, id, total, start, cliff, end, revocable)
                };
                let key = schedule_pda(&env.project, &b, id);
                let ix = env.create_schedule_ix(&admin.pubkey(), args);
                if env.send(&[ix], &[&admin]).is_ok() {
                    self.schedules.push(key);
                }
            }
            Action::Claim(i) => {
                if let (Some(s), Some(o)) =
                    (self.sched(i), self.sched(i).and_then(|s| self.owner_of(&s)))
                {
                    let u = &self.users[o];
                    let ix = self.env.claim_ix(&u.key(), &s, &u.ata);
                    let kp = u.kp.insecure_clone();
                    let _ = self.env.send(&[ix], &[&kp]);
                }
            }
            Action::Revoke(i) => {
                if let Some(s) = self.sched(i) {
                    if !exists(&self.env.svm, &s) {
                        return;
                    }
                    let staked = exists(&self.env.svm, &stake_pda(&s));
                    let ix = if staked {
                        let pos = self.env.position(&s);
                        let o = self.users.iter().position(|u| u.key() == pos.owner);
                        match o {
                            Some(o) => {
                                let u = &self.users[o];
                                self.env
                                    .revoke_ix(&admin.pubkey(), &s, Some((&u.key(), &u.ata)))
                            }
                            None => return,
                        }
                    } else {
                        self.env.revoke_ix(&admin.pubkey(), &s, None)
                    };
                    let _ = self.env.send(&[ix], &[&admin]);
                }
            }
            Action::Warp(dt) => {
                let now = env.now();
                env.warp(now + dt);
            }
            Action::InitPool { rate, max_mult } => {
                let _ = env.init_pool(rate, 365 * DAY as u64, max_mult);
            }
            Action::FundRewards(x) => {
                let _ = env.fund_rewards(x);
            }
            Action::SetRate(r) => {
                let _ = env.set_rate(r);
            }
            Action::Stake { sched, pct, lock } => {
                if let (Some(s), Some(o)) = (
                    self.sched(sched),
                    self.sched(sched).and_then(|s| self.owner_of(&s)),
                ) {
                    let rem = self.env.schedule(&s).remaining();
                    let amt = (u128::from(rem) * u128::from(pct) / 100) as u64;
                    let u = &self.users[o];
                    let ix = self.env.stake_ix(&u.key(), &s, amt, lock);
                    let kp = u.kp.insecure_clone();
                    let _ = self.env.send(&[ix], &[&kp]);
                }
            }
            Action::Unstake { sched, pct } => {
                if let (Some(s), Some(o)) = (
                    self.sched(sched),
                    self.sched(sched).and_then(|s| self.owner_of(&s)),
                ) {
                    let staked = self.env.schedule(&s).staked;
                    let amt = (u128::from(staked) * u128::from(pct) / 100) as u64;
                    let u = &self.users[o];
                    let ix = self.env.unstake_ix(&u.key(), &s, amt);
                    let kp = u.kp.insecure_clone();
                    let _ = self.env.send(&[ix], &[&kp]);
                }
            }
            Action::ClaimRewards(i) => {
                if let Some(s) = self.sched(i) {
                    if !exists(&self.env.svm, &stake_pda(&s)) {
                        return;
                    }
                    let owner = self.env.position(&s).owner;
                    if let Some(u) = self.users.iter().find(|u| u.key() == owner) {
                        let ix = self.env.claim_rewards_ix(&u.key(), &s, &u.ata);
                        let kp = u.kp.insecure_clone();
                        let _ = self.env.send(&[ix], &[&kp]);
                    }
                }
            }
            Action::List { sched, price } => {
                if let (Some(s), Some(o)) = (
                    self.sched(sched),
                    self.sched(sched).and_then(|s| self.owner_of(&s)),
                ) {
                    let now = self.env.now();
                    let u = &self.users[o];
                    let ix =
                        self.env
                            .list_ix(&u.key(), &s, &self.quote_mint, price, now + 30 * DAY);
                    let kp = u.kp.insecure_clone();
                    let _ = self.env.send(&[ix], &[&kp]);
                }
            }
            Action::Buy { sched, buyer } => {
                if let Some(s) = self.sched(sched) {
                    if !exists(&self.env.svm, &listing_pda(&s)) {
                        return;
                    }
                    let l = self.env.listing(&s);
                    let Some(seller) = self.users.iter().position(|u| u.key() == l.seller) else {
                        return;
                    };
                    let before = self.env.schedule(&s);
                    let b = &self.users[buyer];
                    let ix = self.env.buy_ix(
                        &b.key(),
                        &s,
                        &l.seller,
                        &self.quote_mint,
                        &self.quote[buyer],
                        &self.quote[seller],
                        SPL_TOKEN,
                        l.price,
                    );
                    let kp = b.kp.insecure_clone();
                    if self.env.send(&[ix], &[&kp]).is_ok() {
                        let after = self.env.schedule(&s);
                        assert_eq!(after.beneficiary, b.key());
                        assert_eq!(
                            (
                                after.total,
                                after.released,
                                after.clawed_back,
                                after.start_ts,
                                after.cliff_ts,
                                after.end_ts,
                                after.revocable,
                                after.milestones.clone()
                            ),
                            (
                                before.total,
                                before.released,
                                before.clawed_back,
                                before.start_ts,
                                before.cliff_ts,
                                before.end_ts,
                                before.revocable,
                                before.milestones.clone()
                            ),
                            "OTC sale changed the schedule's terms"
                        );
                    }
                }
            }
            Action::Cancel(i) => {
                if let Some(s) = self.sched(i) {
                    if !exists(&self.env.svm, &listing_pda(&s)) {
                        return;
                    }
                    let seller = self.env.listing(&s).seller;
                    if let Some(u) = self.users.iter().find(|u| u.key() == seller) {
                        let ix = self.env.cancel_listing_ix(&u.key(), &s);
                        let kp = u.kp.insecure_clone();
                        let _ = self.env.send(&[ix], &[&kp]);
                    }
                }
            }
            Action::Close(i) => {
                if let Some(s) = self.sched(i) {
                    if exists(&self.env.svm, &s) {
                        let payer = self.env.schedule(&s).rent_payer;
                        let ix = self.env.close_ix(&s, &payer);
                        let _ = self.env.send(&[ix], &[]);
                    }
                }
            }
        }
    }

    /// Coverage counters: (schedules, claimed, revoked, staked now, sold, rewards paid).
    fn coverage(&self) -> [u64; 6] {
        let mut c = [0u64; 6];
        for s in &self.schedules {
            if !exists(&self.env.svm, s) {
                continue;
            }
            let x = self.env.schedule(s);
            c[0] += 1;
            c[1] += u64::from(x.released > 0);
            c[2] += u64::from(x.revoked_at != 0);
            c[3] += u64::from(x.staked > 0);
            c[4] += u64::from(x.beneficiary != x.seed_key);
        }
        if exists(&self.env.svm, &stake_pool_pda(&self.env.project)) {
            c[5] += u64::from(self.env.pool().rewards_paid > 0);
        }
        c
    }

    fn check(&self, initial_tokens: u128) {
        self.env.check_invariants(&self.schedules);
        let p = self.env.project();
        if !self.fee {
            assert_eq!(
                self.env.balance(&self.env.vault),
                p.unallocated + p.obligated,
                "vault != unallocated + obligated"
            );
            assert_eq!(self.total_tokens(), initial_tokens, "tokens not conserved");
            if exists(&self.env.svm, &stake_pool_pda(&self.env.project)) {
                let pool = self.env.pool();
                assert_eq!(
                    self.env.balance(&reward_vault_pda(&self.env.project)),
                    pool.rewards_funded - pool.rewards_paid
                );
            }
        } else {
            // Fees leave the system (withheld in recipient accounts).
            assert!(self.total_tokens() <= initial_tokens);
        }
        // Every live schedule with a stake position is consistent with it.
        for s in &self.schedules {
            if exists(&self.env.svm, s) && exists(&self.env.svm, &stake_pda(s)) {
                assert_eq!(self.env.position(s).amount, self.env.schedule(s).staked);
            }
        }
    }
}

fn cases() -> u32 {
    std::env::var("TIDELOCK_FUZZ_CASES")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(48)
}

#[test]
fn fuzz_vesting_staking_otc_invariants() {
    let mut runner = TestRunner::new(Config {
        cases: cases(),
        failure_persistence: None,
        ..Config::default()
    });
    let strategy = (
        any::<bool>(),
        prop_oneof![Just(0u64), 1u64..20_000],
        proptest::collection::vec(action(), 1..60),
    );
    let steps = std::cell::Cell::new(0u64);
    let cov = std::cell::Cell::new([0u64; 6]);
    let result = runner.run(&strategy, |(fee, rate, actions)| {
        let mut h = Harness::new(fee, rate);
        let initial = h.total_tokens();
        for a in &actions {
            h.run(a);
            h.check(initial);
            steps.set(steps.get() + 1);
        }
        let mut c = cov.get();
        for (t, x) in c.iter_mut().zip(h.coverage()) {
            *t += x;
        }
        cov.set(c);
        Ok(())
    });
    let c = cov.get();
    println!(
        "fuzz: {} cases, {} actions; schedules {} claimed {} revoked {} staked {} sold {} pools-paying {}",
        cases(),
        steps.get(),
        c[0], c[1], c[2], c[3], c[4], c[5]
    );
    if let Err(e) = result {
        panic!("{e}");
    }
}
