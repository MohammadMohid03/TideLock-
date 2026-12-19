//! Phase 4: the Realms voter-weight plugin. SPL Governance is not loaded
//! here: a realm account in the RealmV2 layout is written directly, owned by
//! a stand-in executable program. The real integration runs on devnet
//! (`scripts/devnet`).

#![allow(clippy::result_large_err)]

mod common;

use anchor_lang::prelude::{AccountMeta, Clock, Pubkey};
use anchor_lang::solana_program::instruction::Instruction;
use common::*;
use litesvm::types::TransactionMetadata;
use solana_account::Account;
use solana_keypair::Keypair;
use solana_signer::Signer;
use tidelock_voter::realm::{encode_realm, RealmInfo};
use tidelock_voter::{Registrar, VoterWeightRecord, REGISTRAR_SEED, VOTER_WEIGHT_SEED};

const M: u64 = 1_000_000;
/// Stand-in governance program (any executable account works).
const GOV: Pubkey = tidelock_airdrop::ID;

struct Dao {
    env: Env,
    realm: Pubkey,
    realm_authority: Keypair,
    registrar: Pubkey,
}

fn put_realm(env: &mut Env, owner: Pubkey, info: &RealmInfo) -> Pubkey {
    let realm = Pubkey::new_unique();
    let data = encode_realm(info, "Tidelock DAO");
    let lamports = env.svm.minimum_balance_for_rent_exemption(data.len());
    env.svm
        .set_account(
            realm,
            Account {
                lamports,
                data,
                owner,
                executable: false,
                rent_epoch: 0,
            },
        )
        .unwrap();
    realm
}

fn registrar_pda(realm: &Pubkey, mint: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[REGISTRAR_SEED, realm.as_ref(), mint.as_ref()],
        &tidelock_voter::ID,
    )
    .0
}

fn vwr_pda(realm: &Pubkey, mint: &Pubkey, owner: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[
            VOTER_WEIGHT_SEED,
            realm.as_ref(),
            mint.as_ref(),
            owner.as_ref(),
        ],
        &tidelock_voter::ID,
    )
    .0
}

fn create_registrar_ix(
    env: &Env,
    realm: Pubkey,
    authority: Pubkey,
    gov: Pubkey,
    mint: Pubkey,
    project: Pubkey,
) -> Instruction {
    build(
        tidelock_voter::ID,
        &tidelock_voter::accounts::CreateRegistrar {
            payer: env.payer.pubkey(),
            realm_authority: authority,
            realm,
            governance_program: gov,
            governing_token_mint: mint,
            vesting_project: project,
            registrar: registrar_pda(&realm, &mint),
            system_program: anchor_lang::system_program::ID,
        },
        &tidelock_voter::instruction::CreateRegistrar {},
    )
}

fn dao() -> Dao {
    let mut env = Env::new();
    let realm_authority = Keypair::new();
    let info = RealmInfo {
        community_mint: env.mint,
        council_mint: None,
        authority: Some(realm_authority.pubkey()),
    };
    let realm = put_realm(&mut env, GOV, &info);
    let ix = create_registrar_ix(
        &env,
        realm,
        realm_authority.pubkey(),
        GOV,
        env.mint,
        env.project,
    );
    ok(env.send(&[ix], &[&realm_authority]));
    let registrar = registrar_pda(&realm, &env.mint);
    Dao {
        env,
        realm,
        realm_authority,
        registrar,
    }
}

impl Dao {
    fn create_record(&mut self, owner: &Pubkey) -> Pubkey {
        let key = vwr_pda(&self.realm, &self.env.mint, owner);
        let ix = build(
            tidelock_voter::ID,
            &tidelock_voter::accounts::CreateVoterWeightRecord {
                payer: self.env.payer.pubkey(),
                registrar: self.registrar,
                voter_weight_record: key,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_voter::instruction::CreateVoterWeightRecord { owner: *owner },
        );
        ok(self.env.send(&[ix], &[]));
        key
    }

    fn update(&mut self, record: &Pubkey, mut inputs: Vec<Pubkey>, sort: bool) -> TxResult {
        if sort {
            inputs.sort();
        }
        let mut ix = build(
            tidelock_voter::ID,
            &tidelock_voter::accounts::UpdateVoterWeightRecord {
                registrar: self.registrar,
                voter_weight_record: *record,
            },
            &tidelock_voter::instruction::UpdateVoterWeightRecord {},
        );
        ix.accounts
            .extend(inputs.iter().map(|k| AccountMeta::new_readonly(*k, false)));
        self.env.send(&[ix], &[])
    }

    fn weight(&self, record: &Pubkey) -> VoterWeightRecord {
        fetch(&self.env.svm, record)
    }
}

#[test]
fn registrar_requires_realm_authority_and_matching_mint() {
    let mut env = Env::new();
    let auth = Keypair::new();
    let info = RealmInfo {
        community_mint: env.mint,
        council_mint: None,
        authority: Some(auth.pubkey()),
    };
    let realm = put_realm(&mut env, GOV, &info);
    let mallory = Keypair::new();

    let ix = create_registrar_ix(&env, realm, mallory.pubkey(), GOV, env.mint, env.project);
    assert_err(env.send(&[ix], &[&mallory]), "NotRealmAuthority");
    // Realm owned by another program.
    let ix = create_registrar_ix(
        &env,
        realm,
        auth.pubkey(),
        tidelock_vesting::ID,
        env.mint,
        env.project,
    );
    assert_err(env.send(&[ix], &[&auth]), "InvalidRealm");
    // Not a realm at all.
    let fake = put_realm(&mut env, GOV, &info);
    let mut acct = env.svm.get_account(&fake).unwrap();
    acct.data[0] = 2;
    env.svm.set_account(fake, acct).unwrap();
    let ix = create_registrar_ix(&env, fake, auth.pubkey(), GOV, env.mint, env.project);
    assert_err(env.send(&[ix], &[&auth]), "InvalidRealm");
    // Mint not in the realm.
    let payer = env.payer.insecure_clone();
    let other_mint = create_mint(&mut env.svm, &payer, &auth.pubkey(), SPL_TOKEN, &[]);
    let ix = create_registrar_ix(&env, realm, auth.pubkey(), GOV, other_mint, env.project);
    assert_err(env.send(&[ix], &[&auth]), "MintNotInRealm");
    // Council mint is accepted, but the vesting project must match it.
    let info2 = RealmInfo {
        community_mint: other_mint,
        council_mint: Some(env.mint),
        authority: Some(auth.pubkey()),
    };
    let realm2 = put_realm(&mut env, GOV, &info2);
    let ix = create_registrar_ix(&env, realm2, auth.pubkey(), GOV, other_mint, env.project);
    assert_err(env.send(&[ix], &[&auth]), "ProjectMintMismatch");
    let ix = create_registrar_ix(&env, realm2, auth.pubkey(), GOV, env.mint, env.project);
    ok(env.send(&[ix], &[&auth]));

    let ix = create_registrar_ix(&env, realm, auth.pubkey(), GOV, env.mint, env.project);
    ok(env.send(&[ix], &[&auth]));
    let r: Registrar = fetch(&env.svm, &registrar_pda(&realm, &env.mint));
    assert_eq!(
        (
            r.realm,
            r.governing_token_mint,
            r.vesting_project,
            r.governance_program_id
        ),
        (realm, env.mint, env.project, GOV)
    );
}

#[test]
fn weight_is_locked_plus_staked_times_multiplier() {
    let mut d = dao();
    let _ = &d.realm_authority;
    let alice = d.env.user(0);
    let s1 = d.env.schedule_for(linear(
        alice.key(),
        1,
        1_000 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    let s2 = d.env.schedule_for(linear(
        alice.key(),
        2,
        500 * M,
        T0,
        T0,
        T0 + 1_000 * DAY,
        false,
    ));
    ok(d.env.init_pool(0, 365 * DAY as u64, 30_000));
    // Stake 400 of s1 for a full year: 3×.
    ok(d.env.stake(&alice, &s1, 400 * M, 365 * DAY as u64));

    let rec = d.create_record(&alice.key());
    let r = d.weight(&rec);
    assert_eq!(
        (r.governing_token_owner, r.voter_weight, r.realm),
        (alice.key(), 0, d.realm)
    );

    let meta: TransactionMetadata = ok(d.update(&rec, vec![s1, s2, stake_pda(&s1)], true));
    println!(
        "update_voter_weight_record (2 schedules + 1 stake): {} CU",
        meta.compute_units_consumed
    );
    let r = d.weight(&rec);
    // (1000 − 400) + 500 unstaked, + 400 × 3.
    assert_eq!(r.voter_weight, 600 * M + 500 * M + 1_200 * M);
    assert_eq!(
        r.voter_weight_expiry,
        Some(d.env.svm.get_sysvar::<Clock>().slot)
    );

    // Leaving out the stake position only lowers the weight.
    ok(d.update(&rec, vec![s1, s2], true));
    assert_eq!(d.weight(&rec).voter_weight, 1_100 * M);

    // Claimed tokens no longer count.
    d.env.warp(T0 + 500 * DAY);
    ok(d.env.claim(&alice, &s2));
    ok(d.update(&rec, vec![s1, s2, stake_pda(&s1)], true));
    assert_eq!(d.weight(&rec).voter_weight, 600 * M + 250 * M + 1_200 * M);
}

#[test]
fn inputs_are_validated() {
    let mut d = dao();
    let alice = d.env.user(0);
    let bob = d.env.user(0);
    let sa = d.env.schedule_for(linear(
        alice.key(),
        1,
        100 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        false,
    ));
    let sb = d
        .env
        .schedule_for(linear(bob.key(), 1, 100 * M, T0, T0, T0 + 100 * DAY, false));
    let sa2 = d.env.schedule_for(linear(
        alice.key(),
        2,
        100 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        false,
    ));
    ok(d.env.init_pool(0, 1, 10_000));
    ok(d.env.stake(&bob, &sb, M, 0));
    let rec = d.create_record(&alice.key());

    // Duplicates (double counting) and unsorted lists.
    assert_err(d.update(&rec, vec![sa, sa], false), "UnsortedInputs");
    let (lo, hi) = if sa < sa2 { (sa, sa2) } else { (sa2, sa) };
    assert_err(d.update(&rec, vec![hi, lo], false), "UnsortedInputs");
    // Someone else's schedule.
    assert_err(d.update(&rec, vec![sa, sb], true), "ForeignSchedule");
    // A stake position without its schedule.
    assert_err(
        d.update(&rec, vec![sa, stake_pda(&sb)], true),
        "OrphanStake",
    );
    // Accounts that are not Tidelock schedules.
    assert_err(d.update(&rec, vec![d.env.vault], true), "InvalidInput");
    assert_err(d.update(&rec, vec![d.env.project], true), "InvalidInput");

    // A schedule of another project (same owner).
    let mut other = Env::new();
    let foreign = other.schedule_for(linear(
        alice.key(),
        9,
        100 * M,
        T0,
        T0,
        T0 + 100 * DAY,
        false,
    ));
    let acct = other.svm.get_account(&foreign).unwrap();
    d.env.svm.set_account(foreign, acct).unwrap();
    assert_err(d.update(&rec, vec![sa, foreign], true), "ForeignSchedule");

    // Too many inputs.
    let many: Vec<Pubkey> = (0..21).map(|_| Pubkey::new_unique()).collect();
    assert_err(d.update(&rec, many, true), "TooManyInputs");

    ok(d.update(&rec, vec![sa, sa2], true));
    assert_eq!(d.weight(&rec).voter_weight, 200 * M);
}

#[test]
fn record_is_bound_to_registrar() {
    let mut d = dao();
    let alice = d.env.user(0);
    let rec = d.create_record(&alice.key());
    // Creating twice fails.
    let ix = build(
        tidelock_voter::ID,
        &tidelock_voter::accounts::CreateVoterWeightRecord {
            payer: d.env.payer.pubkey(),
            registrar: d.registrar,
            voter_weight_record: rec,
            system_program: anchor_lang::system_program::ID,
        },
        &tidelock_voter::instruction::CreateVoterWeightRecord { owner: alice.key() },
    );
    assert_fails(d.env.send(&[ix], &[]), "already in use");

    // A second realm's registrar cannot update this record.
    let auth = Keypair::new();
    let info = RealmInfo {
        community_mint: d.env.mint,
        council_mint: None,
        authority: Some(auth.pubkey()),
    };
    let realm2 = put_realm(&mut d.env, GOV, &info);
    let ix = create_registrar_ix(
        &d.env,
        realm2,
        auth.pubkey(),
        GOV,
        d.env.mint,
        d.env.project,
    );
    ok(d.env.send(&[ix], &[&auth]));
    let mut ix = build(
        tidelock_voter::ID,
        &tidelock_voter::accounts::UpdateVoterWeightRecord {
            registrar: registrar_pda(&realm2, &d.env.mint),
            voter_weight_record: rec,
        },
        &tidelock_voter::instruction::UpdateVoterWeightRecord {},
    );
    ix.accounts.truncate(2);
    assert_err(d.env.send(&[ix], &[]), "ConstraintSeeds");
}
