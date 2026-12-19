//! Phase 3: OTC sales of vesting positions.

#![allow(clippy::result_large_err)]

mod common;

use anchor_lang::prelude::Pubkey;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;

const M: u64 = 1_000_000;

struct Otc {
    env: Env,
    seller: User,
    buyer: User,
    usdc: Pubkey,
    seller_q: Pubkey,
    buyer_q: Pubkey,
    quote_auth: Keypair,
    s: Pubkey,
}

fn setup(revocable: bool) -> Otc {
    let mut env = Env::new();
    let seller = env.user(0);
    let buyer = env.user(0);
    let s = env.schedule_for(linear(
        seller.key(),
        1,
        1_000 * M,
        T0,
        T0 + 10 * DAY,
        T0 + 100 * DAY,
        revocable,
    ));
    let payer = env.payer.insecure_clone();
    let qa = Keypair::new();
    let usdc = create_mint(&mut env.svm, &payer, &qa.pubkey(), SPL_TOKEN, &[]);
    let seller_q = create_token_account(&mut env.svm, &payer, &usdc, &seller.key());
    let buyer_q = create_token_account(&mut env.svm, &payer, &usdc, &buyer.key());
    mint_to(&mut env.svm, &payer, &usdc, &buyer_q, &qa, 10_000 * M);
    Otc {
        env,
        seller,
        buyer,
        usdc,
        seller_q,
        buyer_q,
        quote_auth: qa,
        s,
    }
}

impl Otc {
    fn list(&mut self, price: u64, expiry: i64) -> TxResult {
        let ix = self
            .env
            .list_ix(&self.seller.key(), &self.s, &self.usdc, price, expiry);
        let kp = self.seller.kp.insecure_clone();
        self.env.send(&[ix], &[&kp])
    }

    fn buy(&mut self, price: u64) -> TxResult {
        let ix = self.env.buy_ix(
            &self.buyer.key(),
            &self.s,
            &self.seller.key(),
            &self.usdc,
            &self.buyer_q,
            &self.seller_q,
            SPL_TOKEN,
            price,
        );
        let kp = self.buyer.kp.insecure_clone();
        self.env.send(&[ix], &[&kp])
    }
}

#[test]
fn sale_moves_the_schedule_unchanged() {
    let mut o = setup(true);
    o.env.warp(T0 + 20 * DAY);
    ok(o.env.claim(&o.seller, &o.s));
    let before = o.env.schedule(&o.s);
    let now = o.env.now();
    ok(o.list(500 * M, now + DAY));
    assert!(o.env.schedule(&o.s).listed);
    let l = o.env.listing(&o.s);
    assert_eq!(
        (l.price, l.seller, l.quote_mint),
        (500 * M, o.seller.key(), o.usdc)
    );

    ok(o.buy(500 * M));
    assert_eq!(o.env.balance(&o.seller_q), 500 * M);
    assert_eq!(o.env.balance(&o.buyer_q), 9_500 * M);
    assert!(!exists(&o.env.svm, &listing_pda(&o.s)));
    let after = o.env.schedule(&o.s);
    assert_eq!(after.beneficiary, o.buyer.key());
    assert!(!after.listed);
    assert_eq!(
        (
            after.total,
            after.released,
            after.start_ts,
            after.cliff_ts,
            after.end_ts,
            after.revocable,
            after.seed_key
        ),
        (
            before.total,
            before.released,
            before.start_ts,
            before.cliff_ts,
            before.end_ts,
            before.revocable,
            before.seed_key
        )
    );

    // The buyer now claims; the seller cannot.
    o.env.warp(T0 + 100 * DAY);
    assert_err(o.env.claim(&o.seller, &o.s), "ConstraintHasOne");
    let buyer = User {
        kp: o.buyer.kp.insecure_clone(),
        ata: o.buyer.ata,
    };
    ok(o.env.claim(&buyer, &o.s));
    assert_eq!(o.env.balance(&o.buyer.ata), 800 * M);
    // Clawback rules moved too: the admin can still revoke (nothing left now).
    o.env.check_invariants(&[o.s]);
}

#[test]
fn buyer_inherits_clawback() {
    let mut o = setup(true);
    let now = o.env.now();
    ok(o.list(100 * M, now + DAY));
    ok(o.buy(100 * M));
    o.env.warp(T0 + 55 * DAY);
    ok(o.env.revoke(&o.s));
    // 55 % vested at revoke time; the buyer keeps that, the rest returns.
    assert_eq!(o.env.schedule(&o.s).clawed_back, 450 * M);
    let buyer = User {
        kp: o.buyer.kp.insecure_clone(),
        ata: o.buyer.ata,
    };
    ok(o.env.claim(&buyer, &o.s));
    assert_eq!(o.env.balance(&o.buyer.ata), 550 * M);
}

#[test]
fn listing_rules() {
    let mut o = setup(true);
    let now = o.env.now();
    assert_err(o.list(0, now + DAY), "ZeroPrice");
    assert_err(o.list(M, now), "ListingExpired");
    // Only the beneficiary lists.
    let ix = o.env.list_ix(&o.buyer.key(), &o.s, &o.usdc, M, now + DAY);
    assert_err(o.env.send(&[ix], &[&o.buyer.kp]), "ConstraintHasOne");

    ok(o.list(M, now + DAY));
    // A listed schedule can neither be claimed nor staked.
    o.env.warp(T0 + 50 * DAY);
    assert_err(o.env.claim(&o.seller, &o.s), "ScheduleListed");
    ok(o.env.init_pool(1, 1, 10_000));
    assert_err(o.env.stake(&o.seller, &o.s, M, 0), "ScheduleListed");
    // Only the seller cancels.
    let ix = o.env.cancel_listing_ix(&o.buyer.key(), &o.s);
    assert_err(o.env.send(&[ix], &[&o.buyer.kp]), "ConstraintHasOne");
    let ix = o.env.cancel_listing_ix(&o.seller.key(), &o.s);
    ok(o.env.send(&[ix], &[&o.seller.kp]));
    assert!(!o.env.schedule(&o.s).listed);
    ok(o.env.claim(&o.seller, &o.s));
}

#[test]
fn staked_or_revoked_schedules_cannot_be_sold() {
    let mut o = setup(true);
    ok(o.env.init_pool(1, 1, 10_000));
    ok(o.env.stake(&o.seller, &o.s, M, 0));
    let now = o.env.now();
    assert_err(o.list(M, now + DAY), "ScheduleStaked");
    ok(o.env.unstake(&o.seller, &o.s, M));
    ok(o.list(M, now + DAY));
    // A clawback is not blocked by a listing, but the sale then fails.
    ok(o.env.revoke(&o.s));
    assert_err(o.buy(M), "AlreadyRevoked");
}

#[test]
fn seller_must_collect_rewards_before_a_sale() {
    let mut o = setup(false);
    ok(o.env.init_pool(1_000, 1, 10_000));
    ok(o.env.fund_rewards(1_000_000));
    ok(o.env.stake(&o.seller, &o.s, M, 0));
    o.env.warp(T0 + 100);
    ok(o.env.unstake(&o.seller, &o.s, M));
    let now = o.env.now();
    ok(o.list(M, now + DAY));
    // Unpaid rewards would be stranded: refused until claimed.
    assert_err(o.buy(M), "ScheduleStaked");
    ok(o.env.claim_rewards(&o.seller, &o.s));
    ok(o.buy(M));
    // The buyer can reuse the empty stake position.
    let buyer = User {
        kp: o.buyer.kp.insecure_clone(),
        ata: o.buyer.ata,
    };
    ok(o.env.stake(&buyer, &o.s, M, 0));
    assert_eq!(o.env.position(&o.s).owner, o.buyer.key());
}

#[test]
fn buy_guards() {
    let mut o = setup(false);
    let now = o.env.now();
    ok(o.list(100 * M, now + DAY));
    // Price must match what the buyer signed for.
    assert_err(o.buy(99 * M), "PriceMismatch");
    // Payment must go to an account the seller owns.
    let payer = o.env.payer.insecure_clone();
    let buyer_q2 = create_token_account(&mut o.env.svm, &payer, &o.usdc, &o.buyer.key());
    let ix = o.env.buy_ix(
        &o.buyer.key(),
        &o.s,
        &o.seller.key(),
        &o.usdc,
        &o.buyer_q,
        &buyer_q2,
        SPL_TOKEN,
        100 * M,
    );
    assert_err(o.env.send(&[ix], &[&o.buyer.kp]), "ConstraintTokenOwner");
    // Wrong seller account.
    let ix = o.env.buy_ix(
        &o.buyer.key(),
        &o.s,
        &o.buyer.key(),
        &o.usdc,
        &o.buyer_q,
        &o.seller_q,
        SPL_TOKEN,
        100 * M,
    );
    assert_err(o.env.send(&[ix], &[&o.buyer.kp]), "ConstraintHasOne");
    // Seller cannot buy their own listing.
    let payer = o.env.payer.insecure_clone();
    let seller_q2 = create_token_account(&mut o.env.svm, &payer, &o.usdc, &o.seller.key());
    mint_to(
        &mut o.env.svm,
        &payer,
        &o.usdc,
        &seller_q2,
        &o.quote_auth,
        100 * M,
    );
    let ix = o.env.buy_ix(
        &o.seller.key(),
        &o.s,
        &o.seller.key(),
        &o.usdc,
        &seller_q2,
        &o.seller_q,
        SPL_TOKEN,
        100 * M,
    );
    assert_err(o.env.send(&[ix], &[&o.seller.kp]), "SelfPurchase");
    // Expired.
    o.env.warp(now + DAY);
    assert_err(o.buy(100 * M), "ListingExpired");
}
