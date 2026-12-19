//! Phase 1: projects, funding, schedules, claims, clawback, admin handover,
//! Token-2022 policy, and a negative test for every account constraint.

mod common;

use anchor_lang::prelude::Pubkey;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;
use tidelock_vesting::math::ScheduleKind;

const M: u64 = 1_000_000; // one token (6 decimals)

#[test]
fn create_project_records_settings() {
    let env = Env::new();
    let p = env.project();
    assert_eq!(p.admin, env.admin.pubkey());
    assert_eq!(p.creator, env.admin.pubkey());
    assert_eq!(p.mint, env.mint);
    assert_eq!(p.vault, env.vault);
    assert_eq!(p.treasury, env.treasury);
    assert_eq!(p.token_program, SPL_TOKEN);
    assert_eq!((p.unallocated, p.obligated), (0, 0));
    assert!(!p.freeze_authority_set && !p.has_transfer_fee);
}

#[test]
fn project_needs_admin_signature_and_is_unique() {
    let mut env = Env::bare(SPL_TOKEN, &[]);
    // Without the admin's signature the transaction cannot even be signed;
    // flipping the signer flag off is caught by Anchor.
    let mut ix = env.create_project_ix(&env.admin.pubkey(), &env.mint);
    ix.accounts[1].is_signer = false;
    assert_err(env.send(&[ix], &[]), "AccountNotSigner");
    let admin = env.admin.insecure_clone();
    let ix = env.create_project_ix(&env.admin.pubkey(), &env.mint);
    ok(env.send(std::slice::from_ref(&ix), &[&admin]));
    assert_fails(env.send(&[ix], &[&admin]), "already in use");
}

#[test]
fn fund_and_withdraw_unallocated() {
    let mut env = Env::new();
    env.fund(500 * M);
    assert_eq!(env.project().unallocated, 500 * M);
    assert_eq!(env.balance(&env.vault), 500 * M);

    // Third parties can fund.
    let donor = env.user(10 * M);
    let ix = env.fund_ix(&donor.key(), &donor.ata, 10 * M);
    ok(env.send(&[ix], &[&donor.kp]));
    assert_eq!(env.project().unallocated, 510 * M);

    // Non-admin cannot withdraw.
    let ix = env.withdraw_ix(&donor.key(), &donor.ata, M);
    assert_err(env.send(&[ix], &[&donor.kp]), "ConstraintHasOne");
    // Admin cannot withdraw more than unallocated.
    let admin = env.admin.insecure_clone();
    let ix = env.withdraw_ix(&admin.pubkey(), &env.admin_ata, 511 * M);
    assert_err(env.send(&[ix], &[&admin]), "InsufficientUnallocated");
    let ix = env.withdraw_ix(&admin.pubkey(), &env.admin_ata, 110 * M);
    ok(env.send(&[ix], &[&admin]));
    assert_eq!(env.project().unallocated, 400 * M);
    env.check_invariants(&[]);
}

#[test]
fn assigned_tokens_cannot_be_withdrawn() {
    let mut env = Env::new();
    let alice = env.user(0);
    env.schedule_for(linear(alice.key(), 1, 100 * M, T0, T0, T0 + 100, false));
    let admin = env.admin.insecure_clone();
    let ix = env.withdraw_ix(&admin.pubkey(), &env.admin_ata, 1);
    assert_err(env.send(&[ix], &[&admin]), "InsufficientUnallocated");
}

#[test]
fn linear_schedule_with_cliff() {
    let mut env = Env::new();
    let alice = env.user(0);
    let total = 1_200 * M;
    let s = env.schedule_for(linear(
        alice.key(),
        7,
        total,
        T0,
        T0 + 30 * DAY,
        T0 + 120 * DAY,
        false,
    ));
    assert_eq!(env.project().obligated, total);
    assert_eq!(env.project().unallocated, 0);

    // Before the cliff: nothing.
    env.warp(T0 + 29 * DAY);
    assert_err(env.claim(&alice, &s), "NothingToClaim");

    // At the cliff: a quarter (30 of 120 days) unlocks at once.
    env.warp(T0 + 30 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 300 * M);
    env.check_invariants(&[s]);

    // Halfway.
    env.warp(T0 + 60 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 600 * M);

    // Claiming again in the same second pays nothing.
    assert_err(env.claim(&alice, &s), "NothingToClaim");

    // After the end: everything.
    env.warp(T0 + 400 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), total);
    let sched = env.schedule(&s);
    assert_eq!(sched.released, total);
    assert_eq!(env.project().obligated, 0);
    assert_eq!(env.project().total_released, total);
    env.check_invariants(&[s]);
}

#[test]
fn stepped_linear_schedule() {
    let mut env = Env::new();
    let alice = env.user(0);
    let mut args = linear(alice.key(), 1, 900 * M, T0, T0, T0 + 90 * DAY, false);
    args.period_secs = 30 * DAY as u64;
    let s = env.schedule_for(args);
    env.warp(T0 + 59 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 300 * M);
    env.warp(T0 + 60 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 600 * M);
}

#[test]
fn pure_cliff_schedule() {
    let mut env = Env::new();
    let alice = env.user(0);
    let end = T0 + 365 * DAY;
    let s = env.schedule_for(linear(alice.key(), 1, 50 * M, T0, end, end, false));
    env.warp(end - 1);
    assert_err(env.claim(&alice, &s), "NothingToClaim");
    env.warp(end);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 50 * M);
}

#[test]
fn milestone_schedule() {
    let mut env = Env::new();
    let alice = env.user(0);
    let s = env.schedule_for(milestones(
        alice.key(),
        1,
        1_000 * M,
        &[
            (T0 + DAY, 1_000),
            (T0 + 10 * DAY, 5_000),
            (T0 + 20 * DAY, 10_000),
        ],
        false,
    ));
    let sched = env.schedule(&s);
    assert_eq!(sched.kind, ScheduleKind::Milestones);
    assert_eq!((sched.start_ts, sched.end_ts), (T0 + DAY, T0 + 20 * DAY));
    env.warp(T0 + DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 100 * M);
    env.warp(T0 + 15 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 500 * M);
    env.warp(T0 + 20 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 1_000 * M);
    env.check_invariants(&[s]);
}

#[test]
fn invalid_schedule_args_are_rejected() {
    let mut env = Env::new();
    env.fund(1_000 * M);
    let admin = env.admin.insecure_clone();
    let b = Pubkey::new_unique();
    let cases = [
        (linear(b, 1, 0, T0, T0, T0 + 10, false), "ZeroAmount"),
        (linear(b, 2, M, T0, T0 + 20, T0 + 10, false), "InvalidTimes"),
        (
            linear(b, 3, M, T0 + 10, T0 + 10, T0 + 10, false),
            "InvalidTimes",
        ),
        (linear(b, 4, M, T0, T0 - 1, T0 + 10, false), "InvalidTimes"),
        (
            {
                let mut a = linear(b, 5, M, T0, T0, T0 + 10, false);
                a.period_secs = 11;
                a
            },
            "InvalidPeriod",
        ),
        (milestones(b, 6, M, &[], false), "InvalidMilestones"),
        (
            milestones(b, 7, M, &[(T0, 9_999)], false),
            "InvalidMilestones",
        ),
        (
            milestones(b, 8, M, &[(T0, 5_000), (T0, 10_000)], false),
            "InvalidMilestones",
        ),
        (
            milestones(
                b,
                9,
                M,
                &[(T0, 6_000), (T0 + 1, 5_000), (T0 + 2, 10_000)],
                false,
            ),
            "InvalidMilestones",
        ),
        (
            milestones(
                b,
                10,
                M,
                &[
                    (1, 1),
                    (2, 2),
                    (3, 3),
                    (4, 4),
                    (5, 5),
                    (6, 6),
                    (7, 7),
                    (8, 8),
                    (9, 10_000),
                ],
                false,
            ),
            "InvalidMilestones",
        ),
        (
            linear(Pubkey::default(), 11, M, T0, T0, T0 + 10, false),
            "InvalidBatch",
        ),
        (
            linear(b, 12, 1_001 * M, T0, T0, T0 + 10, false),
            "InsufficientUnallocated",
        ),
    ];
    for (args, err) in cases {
        let ix = env.create_schedule_ix(&admin.pubkey(), args);
        assert_err(env.send(&[ix], &[&admin]), err);
    }
    // Linear schedules may not carry milestones.
    let mut args = linear(b, 13, M, T0, T0, T0 + 10, false);
    args.milestones = vec![tidelock_vesting::math::Milestone {
        ts: T0,
        bps: 10_000,
    }];
    let ix = env.create_schedule_ix(&admin.pubkey(), args);
    assert_err(env.send(&[ix], &[&admin]), "InvalidMilestones");
}

#[test]
fn only_admin_creates_schedules_and_ids_are_unique() {
    let mut env = Env::new();
    env.fund(100 * M);
    let mallory = env.user(0);
    let args = linear(mallory.key(), 1, 10 * M, T0, T0, T0 + 10, false);
    let ix = env.create_schedule_ix(&mallory.key(), args.clone());
    assert_err(env.send(&[ix], &[&mallory.kp]), "ConstraintHasOne");
    let admin = env.admin.insecure_clone();
    let ix = env.create_schedule_ix(&admin.pubkey(), args);
    ok(env.send(std::slice::from_ref(&ix), &[&admin]));
    assert_fails(env.send(&[ix], &[&admin]), "already in use");
}

#[test]
fn batch_create_schedules() {
    let mut env = Env::new();
    env.fund(1_000 * M);
    let users: Vec<Pubkey> = (0..6).map(|_| Pubkey::new_unique()).collect();
    let args: Vec<_> = users
        .iter()
        .enumerate()
        .map(|(i, u)| linear(*u, i as u64, 100 * M, T0, T0, T0 + 100 * DAY, i % 2 == 0))
        .collect();
    let pdas: Vec<Pubkey> = args
        .iter()
        .map(|a| schedule_pda(&env.project, &a.beneficiary, a.id))
        .collect();

    // Someone pre-funds one of the addresses to try to block creation.
    let griefer = env.user(0);
    let ix = system_transfer_ix(&griefer.key(), &pdas[2], 1_000_000);
    ok(env.send(&[ix], &[&griefer.kp]));

    let admin = env.admin.insecure_clone();
    let ix = env.create_schedules_ix(args.clone(), &pdas);
    let meta = ok(env.send(&[ix], &[&admin]));
    println!("create_schedules x6: {} CU", meta.compute_units_consumed);
    for (pda, a) in pdas.iter().zip(&args) {
        let s = env.schedule(pda);
        assert_eq!(s.beneficiary, a.beneficiary);
        assert_eq!(s.total, 100 * M);
        assert_eq!(s.revocable, a.revocable);
    }
    let p = env.project();
    assert_eq!(
        (p.obligated, p.unallocated, p.schedules_created),
        (600 * M, 400 * M, 6)
    );
    env.check_invariants(&pdas);

    // Wrong account order, count mismatch and empty batches fail.
    let more: Vec<_> = (10..12)
        .map(|i| linear(Pubkey::new_unique(), i, M, T0, T0, T0 + 10, false))
        .collect();
    let more_pdas: Vec<Pubkey> = more
        .iter()
        .map(|a| schedule_pda(&env.project, &a.beneficiary, a.id))
        .collect();
    let ix = env.create_schedules_ix(more.clone(), &[more_pdas[1], more_pdas[0]]);
    assert_err(env.send(&[ix], &[&admin]), "InvalidScheduleAccount");
    let ix = env.create_schedules_ix(more.clone(), &more_pdas[..1]);
    assert_err(env.send(&[ix], &[&admin]), "InvalidBatch");
    let ix = env.create_schedules_ix(vec![], &[]);
    assert_err(env.send(&[ix], &[&admin]), "InvalidBatch");
    // Re-creating an existing schedule fails.
    let ix = env.create_schedules_ix(vec![args[0].clone()], &pdas[..1]);
    assert_err(env.send(&[ix], &[&admin]), "ScheduleExists");
    // Non-admin cannot batch.
    let mut ix = env.create_schedules_ix(more, &more_pdas);
    ix.accounts[1].pubkey = griefer.key();
    assert_err(env.send(&[ix], &[&griefer.kp]), "ConstraintHasOne");
}

#[test]
fn funded_schedule_by_third_party() {
    let mut env = Env::new();
    let sponsor = env.user(100 * M);
    let alice = env.user(0);
    let args = linear(alice.key(), 1, 40 * M, T0, T0, T0 + 40, false);
    let ix = env.create_funded_ix(&sponsor.key(), &sponsor.ata, args);
    ok(env.send(&[ix], &[&sponsor.kp]));
    assert_eq!(env.project().obligated, 40 * M);
    assert_eq!(env.project().unallocated, 0);
    assert_eq!(env.balance(&sponsor.ata), 60 * M);

    // Only the admin may fund a revocable schedule.
    let args = linear(alice.key(), 2, M, T0, T0, T0 + 40, true);
    let ix = env.create_funded_ix(&sponsor.key(), &sponsor.ata, args.clone());
    assert_err(env.send(&[ix], &[&sponsor.kp]), "RevocableNeedsAdmin");
    let admin = env.admin.insecure_clone();
    let ix = env.create_funded_ix(&admin.pubkey(), &env.admin_ata, args);
    ok(env.send(&[ix], &[&admin]));

    // The source must belong to the funder.
    let args = linear(alice.key(), 3, M, T0, T0, T0 + 40, false);
    let ix = env.create_funded_ix(&alice.key(), &sponsor.ata, args);
    assert_err(env.send(&[ix], &[&alice.kp]), "ConstraintTokenOwner");
}

#[test]
fn claim_constraints() {
    let mut env = Env::new();
    let alice = env.user(0);
    let bob = env.user(0);
    let s = env.schedule_for(linear(alice.key(), 1, 10 * M, T0, T0, T0 + 10, false));
    env.warp(T0 + 10);

    // Wrong signer.
    let ix = env.claim_ix(&bob.key(), &s, &bob.ata);
    assert_err(env.send(&[ix], &[&bob.kp]), "ConstraintHasOne");

    // Schedule of another project.
    let mut other = Env::new();
    let carol = other.user(0);
    let foreign = other.schedule_for(linear(carol.key(), 1, M, T0, T0, T0 + 10, false));
    let acct = other.svm.get_account(&foreign).unwrap();
    env.svm.set_account(foreign, acct).unwrap();
    let ix = env.claim_ix(&carol.key(), &foreign, &alice.ata);
    let carol_kp = carol.kp.insecure_clone();
    env.svm.airdrop(&carol_kp.pubkey(), 1_000_000_000).unwrap();
    assert_err(env.send(&[ix], &[&carol_kp]), "ConstraintHasOne");

    // Wrong vault.
    let mut ix = env.claim_ix(&alice.key(), &s, &alice.ata);
    ix.accounts[4].pubkey = bob.ata;
    assert_err(env.send(&[ix], &[&alice.kp]), "ConstraintHasOne");

    // Destination of another mint.
    let other_mint = create_mint(
        &mut env.svm,
        &env.payer,
        &Pubkey::new_unique(),
        SPL_TOKEN,
        &[],
    );
    let payer = env.payer.insecure_clone();
    let wrong = create_token_account(&mut env.svm, &payer, &other_mint, &alice.key());
    let ix = env.claim_ix(&alice.key(), &s, &wrong);
    assert_err(env.send(&[ix], &[&alice.kp]), "ConstraintTokenMint");

    // A beneficiary may send to any token account of the mint.
    let ix = env.claim_ix(&alice.key(), &s, &bob.ata);
    ok(env.send(&[ix], &[&alice.kp]));
    assert_eq!(env.balance(&bob.ata), 10 * M);
}

#[test]
fn revoke_claws_back_unvested() {
    let mut env = Env::new();
    let alice = env.user(0);
    let total = 1_000 * M;
    let s = env.schedule_for(linear(alice.key(), 1, total, T0, T0, T0 + 100 * DAY, true));
    env.warp(T0 + 25 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 250 * M);

    env.warp(T0 + 40 * DAY);
    let treasury_before = env.balance(&env.treasury);
    ok(env.revoke(&s));
    let sched = env.schedule(&s);
    assert_eq!(sched.clawed_back, 600 * M);
    assert_eq!(env.balance(&env.treasury) - treasury_before, 600 * M);
    assert_eq!(env.project().total_clawed_back, 600 * M);
    env.check_invariants(&[s]);

    // Vested-but-unclaimed stays with the beneficiary; vesting is frozen.
    env.warp(T0 + 400 * DAY);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 400 * M);
    assert_err(env.claim(&alice, &s), "NothingToClaim");
    assert_eq!(env.project().obligated, 0);
    assert_err(env.revoke(&s), "AlreadyRevoked");
    env.check_invariants(&[s]);
}

#[test]
fn revoke_constraints() {
    let mut env = Env::new();
    let alice = env.user(0);
    let fixed = env.schedule_for(linear(alice.key(), 1, 10 * M, T0, T0, T0 + 10, false));
    assert_err(env.revoke(&fixed), "NotRevocable");
    let s = env.schedule_for(linear(alice.key(), 2, 10 * M, T0, T0, T0 + 10, true));

    // Non-admin.
    let ix = env.revoke_ix(&alice.key(), &s, None);
    assert_err(env.send(&[ix], &[&alice.kp]), "ConstraintHasOne");
    // Wrong treasury.
    let admin = env.admin.insecure_clone();
    let mut ix = env.revoke_ix(&admin.pubkey(), &s, None);
    ix.accounts[5].pubkey = alice.ata;
    assert_err(env.send(&[ix], &[&admin]), "ConstraintHasOne");
    // Revoke before start: everything goes back.
    ok(env.revoke(&s));
    assert_eq!(env.schedule(&s).clawed_back, 10 * M);
}

#[test]
fn admin_handover_is_two_step() {
    let mut env = Env::new();
    let admin = env.admin.insecure_clone();
    let new_admin = Keypair::new();
    let mallory = Keypair::new();
    env.svm.airdrop(&mallory.pubkey(), 1_000_000_000).unwrap();

    // Accept without a proposal.
    let ix = env.accept_admin_ix(&new_admin.pubkey());
    assert_err(env.send(&[ix], &[&new_admin]), "NotPendingAdmin");
    // Non-admin cannot propose.
    let ix = env.update_admin_ix(&mallory.pubkey(), mallory.pubkey());
    assert_err(env.send(&[ix], &[&mallory]), "ConstraintHasOne");

    let ix = env.update_admin_ix(&admin.pubkey(), new_admin.pubkey());
    ok(env.send(&[ix], &[&admin]));
    assert_eq!(env.project().admin, admin.pubkey());
    // Someone else cannot accept.
    let ix = env.accept_admin_ix(&mallory.pubkey());
    assert_err(env.send(&[ix], &[&mallory]), "NotPendingAdmin");
    let ix = env.accept_admin_ix(&new_admin.pubkey());
    ok(env.send(&[ix], &[&new_admin]));
    let p = env.project();
    assert_eq!(p.admin, new_admin.pubkey());
    assert_eq!(p.pending_admin, Pubkey::default());
    // PDA seeds still use the creator, so the vault keeps working.
    assert_eq!(p.creator, admin.pubkey());
    env.fund(M);
    let ix = env.withdraw_ix(&new_admin.pubkey(), &env.admin_ata, M);
    ok(env.send(&[ix], &[&new_admin]));
    // The old admin lost its rights.
    let ix = env.update_admin_ix(&admin.pubkey(), admin.pubkey());
    assert_err(env.send(&[ix], &[&admin]), "ConstraintHasOne");
}

#[test]
fn close_finished_schedule_refunds_rent() {
    let mut env = Env::new();
    let alice = env.user(0);
    let s = env.schedule_for(linear(alice.key(), 1, 10 * M, T0, T0, T0 + 10, false));
    let payer = env.payer.pubkey();
    let ix = env.close_ix(&s, &payer);
    assert_err(env.send(&[ix], &[]), "ScheduleNotFinished");
    env.warp(T0 + 10);
    ok(env.claim(&alice, &s));
    // Rent must go to the original payer.
    let ix = env.close_ix(&s, &alice.key());
    assert_err(env.send(&[ix], &[]), "ConstraintAddress");
    let before = env.svm.get_account(&payer).unwrap().lamports;
    let ix = env.close_ix(&s, &payer);
    ok(env.send(&[ix], &[]));
    assert!(!exists(&env.svm, &s));
    assert!(env.svm.get_account(&payer).unwrap().lamports > before - 10_000);
}

#[test]
fn token_2022_plain_mint_works() {
    let mut env = Env::with_mint(TOKEN_2022, &[]);
    let alice = env.user(0);
    let s = env.schedule_for(linear(alice.key(), 1, 10 * M, T0, T0, T0 + 10, true));
    env.warp(T0 + 5);
    ok(env.claim(&alice, &s));
    assert_eq!(env.balance(&alice.ata), 5 * M);
    ok(env.revoke(&s));
    env.check_invariants(&[s]);
}

#[test]
fn dangerous_mint_extensions_are_refused() {
    for ext in [MintExt::PermanentDelegate, MintExt::TransferHook] {
        let mut env = Env::bare(TOKEN_2022, &[ext]);
        let admin = env.admin.insecure_clone();
        let ix = env.create_project_ix(&admin.pubkey(), &env.mint);
        assert_err(env.send(&[ix], &[&admin]), "UnsupportedMintExtension");
    }
}

#[test]
fn freeze_authority_is_flagged() {
    let env = Env::with_mint(SPL_TOKEN, &[MintExt::FreezeAuthority]);
    assert!(env.project().freeze_authority_set);
}

#[test]
fn transfer_fee_mint_credits_what_arrives() {
    // 1 % fee on every transfer.
    let mut env = Env::with_mint(TOKEN_2022, &[MintExt::TransferFeeBps(100)]);
    assert!(env.project().has_transfer_fee);
    env.fund(1_000 * M);
    // Only 990 arrived, so only 990 can be assigned.
    assert_eq!(env.project().unallocated, 990 * M);
    assert_eq!(env.balance(&env.vault), 990 * M);

    let alice = env.user(0);
    let sponsor = env.user(100 * M);
    let args = linear(alice.key(), 1, 100 * M, T0, T0, T0 + 10, false);
    let s = schedule_pda(&env.project, &alice.key(), 1);
    let ix = env.create_funded_ix(&sponsor.key(), &sponsor.ata, args);
    ok(env.send(&[ix], &[&sponsor.kp]));
    // The funded schedule is backed by the 99 that arrived.
    assert_eq!(env.schedule(&s).total, 99 * M);
    env.warp(T0 + 10);
    ok(env.claim(&alice, &s));
    // The payout is charged the fee again on the way out.
    assert_eq!(env.balance(&alice.ata), 99 * M - 99 * M / 100);
    env.check_invariants(&[s]);
}
