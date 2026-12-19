//! Compute-unit cost of every vesting instruction, with regression budgets.
//! `cargo test -p tidelock-tests --test compute_units -- --nocapture`
//! prints the table recorded in `docs/COMPUTE_UNITS.md`.

mod common;

use common::*;
use solana_signer::Signer;

const M: u64 = 1_000_000;

fn row(table: &mut Vec<(String, u64)>, name: &str, meta: litesvm::types::TransactionMetadata) {
    table.push((name.to_string(), meta.compute_units_consumed));
}

#[test]
fn vesting_compute_units() {
    let mut t: Vec<(String, u64)> = Vec::new();
    let mut env = Env::bare(SPL_TOKEN, &[]);
    let admin = env.admin.insecure_clone();
    let ix = env.create_project_ix(&admin.pubkey(), &env.mint);
    row(&mut t, "create_project", ok(env.send(&[ix], &[&admin])));

    let ix = env.fund_ix(&admin.pubkey(), &env.admin_ata, 10_000 * M);
    row(&mut t, "fund_vault", ok(env.send(&[ix], &[&admin])));

    let alice = env.user(0);
    let args = linear(alice.key(), 1, 1_000 * M, T0, T0, T0 + 100 * DAY, true);
    let s = schedule_pda(&env.project, &alice.key(), 1);
    let ix = env.create_schedule_ix(&admin.pubkey(), args);
    row(&mut t, "create_schedule", ok(env.send(&[ix], &[&admin])));

    let args = milestones(
        alice.key(),
        2,
        100 * M,
        &[
            (T0 + DAY, 2_500),
            (T0 + 2 * DAY, 5_000),
            (T0 + 3 * DAY, 10_000),
        ],
        false,
    );
    let ix = env.create_schedule_ix(&admin.pubkey(), args);
    row(
        &mut t,
        "create_schedule (3 milestones)",
        ok(env.send(&[ix], &[&admin])),
    );

    let batch: Vec<_> = (10..16)
        .map(|i| {
            linear(
                anchor_lang::prelude::Pubkey::new_unique(),
                i,
                10 * M,
                T0,
                T0,
                T0 + DAY,
                false,
            )
        })
        .collect();
    let pdas: Vec<_> = batch
        .iter()
        .map(|a| schedule_pda(&env.project, &a.beneficiary, a.id))
        .collect();
    let ix = env.create_schedules_ix(batch, &pdas);
    let meta = ok(env.send(&[ix], &[&admin]));
    let per = meta.compute_units_consumed / 6;
    row(&mut t, "create_schedules (6, total)", meta);
    t.push(("create_schedules (per schedule)".into(), per));

    let sponsor = env.user(100 * M);
    let args = linear(alice.key(), 3, 50 * M, T0, T0, T0 + DAY, false);
    let ix = env.create_funded_ix(&sponsor.key(), &sponsor.ata, args);
    row(
        &mut t,
        "create_funded_schedule",
        ok(env.send(&[ix], &[&sponsor.kp])),
    );

    env.warp(T0 + 10 * DAY);
    let ix = env.claim_ix(&alice.key(), &s, &alice.ata);
    row(&mut t, "claim", ok(env.send(&[ix], &[&alice.kp])));

    ok(env.init_pool(1_000, 365 * DAY as u64, 20_000));
    row(&mut t, "fund_rewards", ok(env.fund_rewards(100_000 * M)));
    let ix = env.stake_ix(&alice.key(), &s, 100 * M, 30 * DAY as u64);
    row(&mut t, "stake (first)", ok(env.send(&[ix], &[&alice.kp])));
    env.warp(T0 + 11 * DAY);
    let ix = env.stake_ix(&alice.key(), &s, 100 * M, 30 * DAY as u64);
    row(&mut t, "stake (top up)", ok(env.send(&[ix], &[&alice.kp])));
    env.warp(T0 + 50 * DAY);
    let ix = env.claim_rewards_ix(&alice.key(), &s, &alice.ata);
    row(&mut t, "claim_rewards", ok(env.send(&[ix], &[&alice.kp])));
    let ix = env.unstake_ix(&alice.key(), &s, 50 * M);
    row(&mut t, "unstake", ok(env.send(&[ix], &[&alice.kp])));
    env.warp(T0 + 51 * DAY);
    let ix = env.revoke_ix(&admin.pubkey(), &s, Some((&alice.key(), &alice.ata)));
    row(
        &mut t,
        "revoke (with stake)",
        ok(env.send(&[ix], &[&admin])),
    );

    let bob = env.user(0);
    let s2 = env.schedule_for(linear(bob.key(), 1, 100 * M, T0, T0, T0 + 100 * DAY, true));
    let ix = env.revoke_ix(&admin.pubkey(), &s2, None);
    row(&mut t, "revoke", ok(env.send(&[ix], &[&admin])));

    // OTC
    let carol = env.user(0);
    let s3 = env.schedule_for(linear(
        carol.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    let quote_auth = solana_keypair::Keypair::new();
    let payer = env.payer.insecure_clone();
    let usdc = create_mint(&mut env.svm, &payer, &quote_auth.pubkey(), SPL_TOKEN, &[]);
    let carol_q = create_token_account(&mut env.svm, &payer, &usdc, &carol.key());
    let dave = env.user(0);
    let dave_q = create_token_account(&mut env.svm, &payer, &usdc, &dave.key());
    mint_to(&mut env.svm, &payer, &usdc, &dave_q, &quote_auth, 1_000 * M);
    let now = env.now();
    let ix = env.list_ix(&carol.key(), &s3, &usdc, 50 * M, now + DAY);
    row(&mut t, "list", ok(env.send(&[ix], &[&carol.kp])));
    let ix = env.buy_ix(
        &dave.key(),
        &s3,
        &carol.key(),
        &usdc,
        &dave_q,
        &carol_q,
        SPL_TOKEN,
        50 * M,
    );
    row(&mut t, "buy", ok(env.send(&[ix], &[&dave.kp])));
    let ix = env.list_ix(&dave.key(), &s3, &usdc, 60 * M, now + DAY);
    ok(env.send(&[ix], &[&dave.kp]));
    let ix = env.cancel_listing_ix(&dave.key(), &s3);
    row(&mut t, "cancel_listing", ok(env.send(&[ix], &[&dave.kp])));

    env.warp(T0 + 2_000 * DAY);
    let ix = env.claim_ix(&dave.key(), &s3, &dave.ata);
    ok(env.send(&[ix], &[&dave.kp]));
    let payer_key = env.payer.pubkey();
    let ix = env.close_ix(&s3, &payer_key);
    row(&mut t, "close_schedule", ok(env.send(&[ix], &[])));

    println!("\n| Instruction | Compute units |\n|---|---:|");
    for (name, cu) in &t {
        println!("| `{name}` | {cu} |");
    }
    // Regression budget: no single-schedule instruction above 60k CU.
    for (name, cu) in &t {
        if !name.contains("total") {
            assert!(*cu < 60_000, "{name} used {cu} CU");
        }
    }
}
