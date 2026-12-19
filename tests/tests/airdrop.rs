//! Phase 3: Merkle airdrops (instant and vesting via CPI), including a
//! simulated 10,000-wallet airdrop with its cost.

#![allow(clippy::result_large_err)]

mod common;

use anchor_lang::prelude::Pubkey;
use common::*;
use solana_keypair::Keypair;
use solana_signer::Signer;
use tidelock_airdrop::merkle;
use tidelock_airdrop::{
    schedule_id, Distributor, VestingTerms, BITMAP_SEED, DISTRIBUTOR_SEED, DISTRIBUTOR_VAULT_SEED,
};

const M: u64 = 1_000_000;

fn distributor_pda(admin: &Pubkey, mint: &Pubkey, id: u64) -> Pubkey {
    Pubkey::find_program_address(
        &[
            DISTRIBUTOR_SEED,
            admin.as_ref(),
            mint.as_ref(),
            &id.to_le_bytes(),
        ],
        &tidelock_airdrop::ID,
    )
    .0
}
fn dvault_pda(d: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[DISTRIBUTOR_VAULT_SEED, d.as_ref()], &tidelock_airdrop::ID).0
}
fn bitmap_pda(d: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[BITMAP_SEED, d.as_ref()], &tidelock_airdrop::ID).0
}

struct Drop {
    d: Pubkey,
    claimants: Vec<Keypair>,
    amounts: Vec<u64>,
    levels: Vec<Vec<[u8; 32]>>,
}

impl Drop {
    fn generate(
        n: usize,
        amount: impl Fn(usize) -> u64,
    ) -> (Vec<Keypair>, Vec<u64>, Vec<Vec<[u8; 32]>>) {
        let claimants: Vec<Keypair> = (0..n).map(|_| Keypair::new()).collect();
        let amounts: Vec<u64> = (0..n).map(amount).collect();
        let leaves = claimants
            .iter()
            .zip(&amounts)
            .enumerate()
            .map(|(i, (k, a))| merkle::leaf(i as u64, &k.pubkey(), *a))
            .collect();
        (claimants, amounts, merkle::build_levels(leaves))
    }

    fn root(&self) -> [u8; 32] {
        self.levels.last().map_or([0; 32], |l| l[0])
    }
}

#[allow(clippy::too_many_arguments)]
fn create_ix(
    env: &Env,
    id: u64,
    root: [u8; 32],
    max_total: u64,
    max_claims: u32,
    close_ts: i64,
    vesting: Option<VestingTerms>,
    with_project: bool,
) -> anchor_lang::solana_program::instruction::Instruction {
    let admin = env.admin.pubkey();
    let d = distributor_pda(&admin, &env.mint, id);
    build(
        tidelock_airdrop::ID,
        &tidelock_airdrop::accounts::CreateDistributor {
            admin,
            mint: env.mint,
            distributor: d,
            vault: dvault_pda(&d),
            bitmap: bitmap_pda(&d),
            source: env.admin_ata,
            vesting_project: with_project.then_some(env.project),
            token_program: env.token_program,
            system_program: anchor_lang::system_program::ID,
        },
        &tidelock_airdrop::instruction::CreateDistributor {
            id,
            merkle_root: root,
            max_total,
            max_claims,
            close_ts,
            vesting,
        },
    )
}

fn create(
    env: &mut Env,
    n: usize,
    vesting: Option<VestingTerms>,
    amount: impl Fn(usize) -> u64,
) -> Drop {
    let (claimants, amounts, levels) = Drop::generate(n, amount);
    let total: u64 = amounts.iter().sum();
    let drop = Drop {
        d: distributor_pda(&env.admin.pubkey(), &env.mint, 1),
        claimants,
        amounts,
        levels,
    };
    let close = env.now() + 30 * DAY;
    let ix = create_ix(
        env,
        1,
        drop.root(),
        total,
        n as u32,
        close,
        vesting,
        vesting.is_some(),
    );
    let admin = env.admin.insecure_clone();
    ok(env.send(&[ix], &[&admin]));
    drop
}

#[allow(clippy::too_many_arguments)]
fn claim_ix(
    env: &Env,
    drop: &Drop,
    claimant: &Pubkey,
    index: u64,
    amount: u64,
    proof: Vec<[u8; 32]>,
    destination: Option<Pubkey>,
    vesting: bool,
) -> anchor_lang::solana_program::instruction::Instruction {
    let schedule = schedule_pda(&env.project, claimant, schedule_id(&drop.d, index));
    build(
        tidelock_airdrop::ID,
        &tidelock_airdrop::accounts::ClaimAirdrop {
            claimant: *claimant,
            distributor: drop.d,
            bitmap: bitmap_pda(&drop.d),
            mint: env.mint,
            vault: dvault_pda(&drop.d),
            destination,
            vesting_program: vesting.then_some(tidelock_vesting::ID),
            vesting_project: vesting.then_some(env.project),
            vesting_vault: vesting.then_some(env.vault),
            schedule: vesting.then_some(schedule),
            token_program: env.token_program,
            system_program: anchor_lang::system_program::ID,
        },
        &tidelock_airdrop::instruction::Claim {
            index,
            amount,
            proof,
        },
    )
}

#[test]
fn instant_airdrop_claims_once() {
    let mut env = Env::new();
    let drop = create(&mut env, 5, None, |i| (i as u64 + 1) * M);
    let d: Distributor = fetch(&env.svm, &drop.d);
    assert_eq!((d.funded, d.max_claims, d.num_claimed), (15 * M, 5, 0));
    assert!(!d.is_vesting());

    let dest = env.user(0);
    for i in 0..5 {
        let k = drop.claimants[i].insecure_clone();
        env.svm.airdrop(&k.pubkey(), 1_000_000_000).unwrap();
        let proof = merkle::proof(&drop.levels, i);
        let ix = claim_ix(
            &env,
            &drop,
            &k.pubkey(),
            i as u64,
            drop.amounts[i],
            proof.clone(),
            Some(dest.ata),
            false,
        );
        ok(env.send(std::slice::from_ref(&ix), &[&k]));
        assert_err(env.send(&[ix], &[&k]), "AlreadyClaimed");
    }
    assert_eq!(env.balance(&dest.ata), 15 * M);
    let d: Distributor = fetch(&env.svm, &drop.d);
    assert_eq!((d.total_claimed, d.num_claimed), (15 * M, 5));
}

#[test]
fn bad_claims_are_rejected() {
    let mut env = Env::new();
    let drop = create(&mut env, 4, None, |_| 10 * M);
    let dest = env.user(0);
    let k = drop.claimants[1].insecure_clone();
    let other = drop.claimants[2].insecure_clone();
    env.svm.airdrop(&k.pubkey(), 1_000_000_000).unwrap();
    env.svm.airdrop(&other.pubkey(), 1_000_000_000).unwrap();
    let proof = merkle::proof(&drop.levels, 1);

    // Inflated amount.
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        1,
        11 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    assert_err(env.send(&[ix], &[&k]), "InvalidProof");
    // Someone else's leaf.
    let ix = claim_ix(
        &env,
        &drop,
        &other.pubkey(),
        1,
        10 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    assert_err(env.send(&[ix], &[&other]), "InvalidProof");
    // Wrong index.
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        0,
        10 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    assert_err(env.send(&[ix], &[&k]), "InvalidProof");
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        4,
        10 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    assert_err(env.send(&[ix], &[&k]), "IndexOutOfRange");
    // Missing destination.
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        1,
        10 * M,
        proof.clone(),
        None,
        false,
    );
    assert_err(env.send(&[ix], &[&k]), "DestinationRequired");
    // Wrong vault.
    let mut ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        1,
        10 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    ix.accounts[4].pubkey = env.vault;
    assert_err(env.send(&[ix], &[&k]), "ConstraintHasOne");
    // Wrong bitmap.
    let mut ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        1,
        10 * M,
        proof.clone(),
        Some(dest.ata),
        false,
    );
    ix.accounts[2].pubkey = drop.d;
    assert_fails(env.send(&[ix], &[&k]), "Error");
    // Vesting accounts on an instant drop do not turn it into a vesting one.
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        1,
        10 * M,
        proof,
        Some(dest.ata),
        true,
    );
    ok(env.send(&[ix], &[&k]));
    assert_eq!(env.balance(&dest.ata), 10 * M);
}

#[test]
fn create_distributor_validation() {
    let mut env = Env::new();
    let admin = env.admin.insecure_clone();
    let now = env.now();
    let root = [7u8; 32];
    let cases = [
        (0, 10, now + DAY, "InvalidSettings"),
        (M, 0, now + DAY, "InvalidSettings"),
        (M, 80_001, now + DAY, "InvalidSettings"),
        (M, 10, now, "InvalidSettings"),
    ];
    for (i, (total, claims, close, err)) in cases.into_iter().enumerate() {
        let ix = create_ix(&env, i as u64, root, total, claims, close, None, false);
        assert_err(env.send(&[ix], &[&admin]), err);
    }
    // Vesting terms without a project, and a project without terms.
    let t = VestingTerms {
        start_ts: now,
        cliff_ts: now,
        end_ts: now + DAY,
        period_secs: 0,
    };
    let ix = create_ix(&env, 9, root, M, 10, now + DAY, Some(t), false);
    assert_err(env.send(&[ix], &[&admin]), "VestingAccountsRequired");
    let ix = create_ix(&env, 9, root, M, 10, now + DAY, None, true);
    assert_err(env.send(&[ix], &[&admin]), "VestingAccountsRequired");
    let bad = VestingTerms {
        start_ts: now,
        cliff_ts: now + 2 * DAY,
        end_ts: now + DAY,
        period_secs: 0,
    };
    let ix = create_ix(&env, 9, root, M, 10, now + DAY, Some(bad), true);
    assert_err(env.send(&[ix], &[&admin]), "InvalidSettings");
    // A project of another mint.
    let mut other = Env::new();
    let acct = other.svm.get_account(&other.project).unwrap();
    env.svm.set_account(other.project, acct).unwrap();
    let mut ix = create_ix(&env, 9, root, M, 10, now + DAY, Some(t), true);
    ix.accounts[6].pubkey = other.project;
    assert_err(env.send(&[ix], &[&admin]), "WrongVestingProject");
    let _ = &mut other;
}

#[test]
fn vesting_airdrop_creates_schedules_via_cpi() {
    let mut env = Env::new();
    let now = env.now();
    let terms = VestingTerms {
        start_ts: now,
        cliff_ts: now + 10 * DAY,
        end_ts: now + 100 * DAY,
        period_secs: 0,
    };
    let drop = create(&mut env, 3, Some(terms), |_| 100 * M);
    let d: Distributor = fetch(&env.svm, &drop.d);
    assert!(d.is_vesting());

    let k = drop.claimants[0].insecure_clone();
    env.svm.airdrop(&k.pubkey(), 1_000_000_000).unwrap();
    let proof = merkle::proof(&drop.levels, 0);
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        0,
        100 * M,
        proof.clone(),
        None,
        false,
    );
    assert_err(env.send(&[ix], &[&k]), "VestingAccountsRequired");
    let ix = claim_ix(&env, &drop, &k.pubkey(), 0, 100 * M, proof, None, true);
    let meta = ok(env.send(&[ix], &[&k]));
    println!("vesting claim (CPI): {} CU", meta.compute_units_consumed);

    let s = schedule_pda(&env.project, &k.pubkey(), schedule_id(&drop.d, 0));
    let sched = env.schedule(&s);
    assert_eq!(sched.beneficiary, k.pubkey());
    assert_eq!(sched.total, 100 * M);
    assert!(!sched.revocable);
    assert_eq!(
        (sched.cliff_ts, sched.end_ts),
        (now + 10 * DAY, now + 100 * DAY)
    );
    assert_eq!(env.project().obligated, 100 * M);
    assert_eq!(env.balance(&env.vault), 100 * M);
    assert_eq!(env.balance(&dvault_pda(&drop.d)), 200 * M);

    // The claimant vests like any beneficiary.
    let user = User {
        kp: k.insecure_clone(),
        ata: create_token_account(
            &mut env.svm,
            &env.payer.insecure_clone(),
            &env.mint.clone(),
            &k.pubkey(),
        ),
    };
    env.warp(now + 50 * DAY);
    ok(env.claim(&user, &s));
    assert_eq!(env.balance(&user.ata), 50 * M);
    env.check_invariants(&[s]);

    // Pointing the CPI at another schedule address fails inside vesting.
    let k2 = drop.claimants[1].insecure_clone();
    env.svm.airdrop(&k2.pubkey(), 1_000_000_000).unwrap();
    let mut ix = claim_ix(
        &env,
        &drop,
        &k2.pubkey(),
        1,
        100 * M,
        merkle::proof(&drop.levels, 1),
        None,
        true,
    );
    let n = ix.accounts.len();
    ix.accounts[n - 3].pubkey = schedule_pda(&env.project, &k2.pubkey(), 999);
    assert_fails(env.send(&[ix], &[&k2]), "ConstraintSeeds");
}

#[test]
fn close_after_deadline_returns_the_rest() {
    let mut env = Env::new();
    let drop = create(&mut env, 4, None, |_| 25 * M);
    let k = drop.claimants[0].insecure_clone();
    let dest = env.user(0);
    let ix = claim_ix(
        &env,
        &drop,
        &k.pubkey(),
        0,
        25 * M,
        merkle::proof(&drop.levels, 0),
        Some(dest.ata),
        false,
    );
    ok(env.send(&[ix], &[&k]));

    let admin = env.admin.insecure_clone();
    let close_ix = build(
        tidelock_airdrop::ID,
        &tidelock_airdrop::accounts::CloseDistributor {
            admin: admin.pubkey(),
            distributor: drop.d,
            bitmap: bitmap_pda(&drop.d),
            mint: env.mint,
            vault: dvault_pda(&drop.d),
            destination: env.admin_ata,
            token_program: env.token_program,
        },
        &tidelock_airdrop::instruction::CloseDistributor {},
    );
    assert_err(
        env.send(std::slice::from_ref(&close_ix), &[&admin]),
        "TooEarlyToClose",
    );
    // Not the admin.
    let mut bad = close_ix.clone();
    bad.accounts[0].pubkey = dest.key();
    assert_err(env.send(&[bad], &[&dest.kp]), "ConstraintHasOne");

    env.warp(env.now() + 30 * DAY);
    let before = env.balance(&env.admin_ata);
    ok(env.send(&[close_ix], &[&admin]));
    assert_eq!(env.balance(&env.admin_ata) - before, 75 * M);
    assert!(!exists(&env.svm, &drop.d));
    assert!(!exists(&env.svm, &bitmap_pda(&drop.d)));
    assert!(!exists(&env.svm, &dvault_pda(&drop.d)));
}

/// 10,000 wallets, every one claims. Prints the numbers recorded in
/// docs/AIRDROP_COSTS.md.
#[test]
fn ten_thousand_wallet_airdrop() {
    const N: usize = 10_000;
    let mut env = Env::new();
    let drop = create(&mut env, N, None, |i| 1_000 + i as u64);
    let total: u64 = drop.amounts.iter().sum();
    let dest = env.user(0);
    let bitmap_len = env
        .svm
        .get_account(&bitmap_pda(&drop.d))
        .unwrap()
        .data
        .len();
    let rent = |key: &Pubkey| env.svm.get_account(key).unwrap().lamports;
    let setup_rent = rent(&drop.d) + rent(&bitmap_pda(&drop.d)) + rent(&dvault_pda(&drop.d));

    let (mut min, mut max, mut sum) = (u64::MAX, 0u64, 0u64);
    let mut proof_len = 0;
    for i in 0..N {
        let k = &drop.claimants[i];
        let proof = merkle::proof(&drop.levels, i);
        proof_len = proof_len.max(proof.len());
        let ix = claim_ix(
            &env,
            &drop,
            &k.pubkey(),
            i as u64,
            drop.amounts[i],
            proof,
            Some(dest.ata),
            false,
        );
        let cu = ok(env.send(&[ix], &[k])).compute_units_consumed;
        min = min.min(cu);
        max = max.max(cu);
        sum += cu;
    }
    let d: Distributor = fetch(&env.svm, &drop.d);
    assert_eq!(d.num_claimed as usize, N);
    assert_eq!(d.total_claimed, total);
    assert_eq!(env.balance(&dest.ata), total);
    assert_eq!(env.balance(&dvault_pda(&drop.d)), 0);
    println!(
        "10k airdrop: bitmap {bitmap_len} bytes, setup rent {setup_rent} lamports, proof {proof_len} hashes, claim CU min {min} avg {} max {max}",
        sum / N as u64
    );
    assert!(max < 60_000);
}
