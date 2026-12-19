//! LiteSVM harness: loads the programs, creates mints (classic and
//! Token-2022 with extensions), projects and schedules, moves the clock and
//! checks the vault invariants.

#![allow(dead_code)]
// litesvm's error type is large; boxing it would only add noise to tests.
#![allow(clippy::result_large_err)]

use std::path::PathBuf;

use anchor_lang::prelude::{AccountMeta, Clock, Pubkey};
use anchor_lang::solana_program::instruction::Instruction;
use anchor_lang::solana_program::program_pack::Pack;
use anchor_lang::{AccountDeserialize, InstructionData, ToAccountMetas};
use anchor_spl::token_2022::spl_token_2022;
use anchor_spl::token_2022::spl_token_2022::extension::{
    BaseStateWithExtensions, ExtensionType, StateWithExtensions,
};
use litesvm::types::{FailedTransactionMetadata, TransactionMetadata};
use litesvm::LiteSVM;
use solana_keypair::Keypair;
use solana_message::Message;
use solana_signer::Signer;
use solana_transaction::Transaction;
use tidelock_vesting::math::{Milestone, ScheduleKind};
use tidelock_vesting::state::{
    Listing, Project, Schedule, ScheduleArgs, StakePool, StakePosition, LISTING_SEED, PROJECT_SEED,
    REWARD_VAULT_SEED, SCHEDULE_SEED, STAKE_POOL_SEED, STAKE_SEED, VAULT_SEED,
};

pub const SPL_TOKEN: Pubkey = anchor_spl::token::ID;
pub const TOKEN_2022: Pubkey = anchor_spl::token_2022::ID;
pub const DECIMALS: u8 = 6;
/// Test clock start (2023-11-14).
pub const T0: i64 = 1_700_000_000;
pub const DAY: i64 = 86_400;

pub type TxResult = Result<TransactionMetadata, FailedTransactionMetadata>;

pub fn so_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../target/deploy")
        .join(format!("{name}.so"))
}

pub fn new_svm() -> LiteSVM {
    let mut svm = LiteSVM::new();
    for (name, id) in [
        ("tidelock_vesting", tidelock_vesting::ID),
        ("tidelock_airdrop", tidelock_airdrop::ID),
        ("tidelock_voter", tidelock_voter::ID),
    ] {
        svm.add_program_from_file(id, so_path(name))
            .unwrap_or_else(|e| panic!("load {name}: {e:?}; run scripts/build-programs.sh"));
    }
    let mut clock = svm.get_sysvar::<Clock>();
    clock.unix_timestamp = T0;
    svm.set_sysvar::<Clock>(&clock);
    svm
}

pub fn now(svm: &LiteSVM) -> i64 {
    svm.get_sysvar::<Clock>().unix_timestamp
}

pub fn warp_to(svm: &mut LiteSVM, ts: i64) {
    let mut clock = svm.get_sysvar::<Clock>();
    clock.unix_timestamp = ts;
    clock.slot += 1;
    svm.set_sysvar::<Clock>(&clock);
    svm.expire_blockhash();
}

pub fn send(
    svm: &mut LiteSVM,
    payer: &Keypair,
    ixs: &[Instruction],
    extra: &[&Keypair],
) -> TxResult {
    let mut signers: Vec<&Keypair> = vec![payer];
    for s in extra {
        if !signers.iter().any(|x| x.pubkey() == s.pubkey()) {
            signers.push(s);
        }
    }
    let msg = Message::new(ixs, Some(&payer.pubkey()));
    let required = &msg.account_keys[..usize::from(msg.header.num_required_signatures)];
    signers.retain(|s| required.contains(&s.pubkey()));
    let tx = Transaction::new(&signers, msg, svm.latest_blockhash());
    let res = svm.send_transaction(tx);
    svm.expire_blockhash();
    res
}

#[track_caller]
pub fn ok(res: TxResult) -> TransactionMetadata {
    match res {
        Ok(m) => m,
        Err(f) => panic!("tx failed: {:?}\n{}", f.err, f.meta.logs.join("\n")),
    }
}

/// Asserts failure with the given Anchor error name (from program logs).
#[track_caller]
pub fn assert_err(res: TxResult, name: &str) {
    match res {
        Ok(meta) => panic!(
            "expected {name}, got success; logs:\n{}",
            meta.logs.join("\n")
        ),
        Err(f) => {
            let needle = format!("Error Code: {name}.");
            assert!(
                f.meta.logs.iter().any(|l| l.contains(&needle)),
                "expected {name}; err {:?}; logs:\n{}",
                f.err,
                f.meta.logs.join("\n")
            );
        }
    }
}

/// Asserts failure whose logs or error contain `fragment`.
#[track_caller]
pub fn assert_fails(res: TxResult, fragment: &str) {
    match res {
        Ok(meta) => panic!(
            "expected failure, got success; logs:\n{}",
            meta.logs.join("\n")
        ),
        Err(f) => assert!(
            f.meta.logs.iter().any(|l| l.contains(fragment))
                || format!("{:?}", f.err).contains(fragment),
            "expected '{fragment}'; err {:?}; logs:\n{}",
            f.err,
            f.meta.logs.join("\n")
        ),
    }
}

pub fn build(
    program: Pubkey,
    accounts: &impl ToAccountMetas,
    data: &impl InstructionData,
) -> Instruction {
    Instruction {
        program_id: program,
        accounts: accounts.to_account_metas(None),
        data: data.data(),
    }
}

pub fn create_account_ix(
    payer: &Pubkey,
    account: &Pubkey,
    lamports: u64,
    space: usize,
    owner: &Pubkey,
) -> Instruction {
    let mut data = Vec::with_capacity(52);
    data.extend_from_slice(&0u32.to_le_bytes());
    data.extend_from_slice(&lamports.to_le_bytes());
    data.extend_from_slice(&(space as u64).to_le_bytes());
    data.extend_from_slice(owner.as_ref());
    Instruction {
        program_id: anchor_lang::system_program::ID,
        accounts: vec![
            AccountMeta::new(*payer, true),
            AccountMeta::new(*account, true),
        ],
        data,
    }
}

pub fn system_transfer_ix(from: &Pubkey, to: &Pubkey, lamports: u64) -> Instruction {
    let mut data = Vec::with_capacity(12);
    data.extend_from_slice(&2u32.to_le_bytes());
    data.extend_from_slice(&lamports.to_le_bytes());
    Instruction {
        program_id: anchor_lang::system_program::ID,
        accounts: vec![AccountMeta::new(*from, true), AccountMeta::new(*to, false)],
        data,
    }
}

/// Token-2022 mint extensions a test mint can carry.
#[derive(Clone, Copy, Debug)]
pub enum MintExt {
    PermanentDelegate,
    TransferFeeBps(u16),
    TransferHook,
    FreezeAuthority,
}

pub fn create_mint(
    svm: &mut LiteSVM,
    payer: &Keypair,
    authority: &Pubkey,
    program: Pubkey,
    exts: &[MintExt],
) -> Pubkey {
    let mint = Keypair::new();
    let types: Vec<ExtensionType> = exts
        .iter()
        .filter_map(|e| match e {
            MintExt::PermanentDelegate => Some(ExtensionType::PermanentDelegate),
            MintExt::TransferFeeBps(_) => Some(ExtensionType::TransferFeeConfig),
            MintExt::TransferHook => Some(ExtensionType::TransferHook),
            MintExt::FreezeAuthority => None,
        })
        .collect();
    let space = if types.is_empty() {
        spl_token_2022::state::Mint::LEN
    } else {
        ExtensionType::try_calculate_account_len::<spl_token_2022::state::Mint>(&types).unwrap()
    };
    let lamports = svm.minimum_balance_for_rent_exemption(space);
    let mut ixs = vec![create_account_ix(
        &payer.pubkey(),
        &mint.pubkey(),
        lamports,
        space,
        &program,
    )];
    let mut freeze = None;
    for e in exts {
        match e {
            MintExt::PermanentDelegate => ixs.push(
                spl_token_2022::instruction::initialize_permanent_delegate(
                    &program,
                    &mint.pubkey(),
                    authority,
                )
                .unwrap(),
            ),
            MintExt::TransferFeeBps(bps) => ixs.push(
                spl_token_2022::extension::transfer_fee::instruction::initialize_transfer_fee_config(
                    &program,
                    &mint.pubkey(),
                    Some(authority),
                    Some(authority),
                    *bps,
                    u64::MAX,
                )
                .unwrap(),
            ),
            MintExt::TransferHook => ixs.push(
                spl_token_2022::extension::transfer_hook::instruction::initialize(
                    &program,
                    &mint.pubkey(),
                    Some(*authority),
                    Some(tidelock_voter::ID),
                )
                .unwrap(),
            ),
            MintExt::FreezeAuthority => freeze = Some(authority),
        }
    }
    ixs.push(
        spl_token_2022::instruction::initialize_mint2(
            &program,
            &mint.pubkey(),
            authority,
            freeze,
            DECIMALS,
        )
        .unwrap(),
    );
    ok(send(svm, payer, &ixs, &[&mint]));
    mint.pubkey()
}

#[allow(deprecated)]
pub fn create_token_account(
    svm: &mut LiteSVM,
    payer: &Keypair,
    mint: &Pubkey,
    owner: &Pubkey,
) -> Pubkey {
    let mint_acct = svm.get_account(mint).expect("mint");
    let program = mint_acct.owner;
    let space = if program == TOKEN_2022 {
        let state =
            StateWithExtensions::<spl_token_2022::state::Mint>::unpack(&mint_acct.data).unwrap();
        let mint_exts = state.get_extension_types().unwrap();
        let acct_exts = ExtensionType::get_required_init_account_extensions(&mint_exts);
        ExtensionType::try_calculate_account_len::<spl_token_2022::state::Account>(&acct_exts)
            .unwrap()
    } else {
        spl_token_2022::state::Account::LEN
    };
    let acct = Keypair::new();
    let lamports = svm.minimum_balance_for_rent_exemption(space);
    let ixs = [
        create_account_ix(&payer.pubkey(), &acct.pubkey(), lamports, space, &program),
        spl_token_2022::instruction::initialize_account3(&program, &acct.pubkey(), mint, owner)
            .unwrap(),
    ];
    ok(send(svm, payer, &ixs, &[&acct]));
    acct.pubkey()
}

pub fn mint_to(
    svm: &mut LiteSVM,
    payer: &Keypair,
    mint: &Pubkey,
    dest: &Pubkey,
    authority: &Keypair,
    amount: u64,
) {
    let program = svm.get_account(mint).expect("mint").owner;
    let ix = spl_token_2022::instruction::mint_to(
        &program,
        mint,
        dest,
        &authority.pubkey(),
        &[],
        amount,
    )
    .unwrap();
    ok(send(svm, payer, &[ix], &[authority]));
}

pub fn balance(svm: &LiteSVM, account: &Pubkey) -> u64 {
    let acct = svm.get_account(account).expect("token account");
    spl_token_2022::state::Account::unpack_from_slice(
        &acct.data[..spl_token_2022::state::Account::LEN],
    )
    .unwrap()
    .amount
}

pub fn fetch<T: AccountDeserialize>(svm: &LiteSVM, key: &Pubkey) -> T {
    let acct = svm
        .get_account(key)
        .unwrap_or_else(|| panic!("account {key} missing"));
    T::try_deserialize(&mut acct.data.as_slice()).expect("deserialize")
}

pub fn exists(svm: &LiteSVM, key: &Pubkey) -> bool {
    svm.get_account(key).is_some_and(|a| a.lamports > 0)
}

// ---------- PDAs ----------

pub fn project_pda(mint: &Pubkey, creator: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[PROJECT_SEED, mint.as_ref(), creator.as_ref()],
        &tidelock_vesting::ID,
    )
    .0
}
pub fn vault_pda(project: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[VAULT_SEED, project.as_ref()], &tidelock_vesting::ID).0
}
pub fn schedule_pda(project: &Pubkey, seed_key: &Pubkey, id: u64) -> Pubkey {
    Pubkey::find_program_address(
        &[
            SCHEDULE_SEED,
            project.as_ref(),
            seed_key.as_ref(),
            &id.to_le_bytes(),
        ],
        &tidelock_vesting::ID,
    )
    .0
}
pub fn stake_pool_pda(project: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[STAKE_POOL_SEED, project.as_ref()], &tidelock_vesting::ID).0
}
pub fn reward_vault_pda(project: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(
        &[REWARD_VAULT_SEED, project.as_ref()],
        &tidelock_vesting::ID,
    )
    .0
}
pub fn stake_pda(schedule: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[STAKE_SEED, schedule.as_ref()], &tidelock_vesting::ID).0
}
pub fn listing_pda(schedule: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[LISTING_SEED, schedule.as_ref()], &tidelock_vesting::ID).0
}

// ---------- schedule args ----------

#[allow(clippy::too_many_arguments)]
pub fn linear(
    beneficiary: Pubkey,
    id: u64,
    total: u64,
    start: i64,
    cliff: i64,
    end: i64,
    revocable: bool,
) -> ScheduleArgs {
    ScheduleArgs {
        beneficiary,
        id,
        total,
        kind: ScheduleKind::Linear,
        start_ts: start,
        cliff_ts: cliff,
        end_ts: end,
        period_secs: 0,
        milestones: vec![],
        revocable,
    }
}

pub fn milestones(
    beneficiary: Pubkey,
    id: u64,
    total: u64,
    ms: &[(i64, u16)],
    revocable: bool,
) -> ScheduleArgs {
    ScheduleArgs {
        beneficiary,
        id,
        total,
        kind: ScheduleKind::Milestones,
        start_ts: 0,
        cliff_ts: 0,
        end_ts: 0,
        period_secs: 0,
        milestones: ms.iter().map(|&(ts, bps)| Milestone { ts, bps }).collect(),
        revocable,
    }
}

/// A user with SOL and a token account.
pub struct User {
    pub kp: Keypair,
    pub ata: Pubkey,
}

impl User {
    pub fn key(&self) -> Pubkey {
        self.kp.pubkey()
    }
}

/// A project over a fresh mint, with the admin holding `SUPPLY` tokens.
pub struct Env {
    pub svm: LiteSVM,
    pub payer: Keypair,
    pub admin: Keypair,
    pub mint_authority: Keypair,
    pub mint: Pubkey,
    pub token_program: Pubkey,
    pub project: Pubkey,
    pub vault: Pubkey,
    pub treasury: Pubkey,
    pub admin_ata: Pubkey,
}

pub const SUPPLY: u64 = 1_000_000_000_000;

impl Env {
    pub fn new() -> Self {
        Self::with_mint(SPL_TOKEN, &[])
    }

    pub fn with_mint(program: Pubkey, exts: &[MintExt]) -> Self {
        let mut env = Self::bare(program, exts);
        let ix = env.create_project_ix(&env.admin.pubkey(), &env.mint);
        let admin = env.admin.insecure_clone();
        ok(env.send(&[ix], &[&admin]));
        env
    }

    /// Mint, admin and treasury, but no project yet.
    pub fn bare(program: Pubkey, exts: &[MintExt]) -> Self {
        let mut svm = new_svm();
        let payer = Keypair::new();
        let admin = Keypair::new();
        let mint_authority = Keypair::new();
        svm.airdrop(&payer.pubkey(), 1_000_000_000_000).unwrap();
        svm.airdrop(&admin.pubkey(), 10_000_000_000).unwrap();
        let mint = create_mint(&mut svm, &payer, &mint_authority.pubkey(), program, exts);
        let treasury = create_token_account(&mut svm, &payer, &mint, &admin.pubkey());
        let admin_ata = create_token_account(&mut svm, &payer, &mint, &admin.pubkey());
        mint_to(&mut svm, &payer, &mint, &admin_ata, &mint_authority, SUPPLY);
        let project = project_pda(&mint, &admin.pubkey());
        Self {
            svm,
            payer,
            admin,
            mint_authority,
            mint,
            token_program: program,
            project,
            vault: vault_pda(&project),
            treasury,
            admin_ata,
        }
    }

    pub fn send(&mut self, ixs: &[Instruction], extra: &[&Keypair]) -> TxResult {
        send(&mut self.svm, &self.payer, ixs, extra)
    }

    pub fn now(&self) -> i64 {
        now(&self.svm)
    }

    pub fn warp(&mut self, ts: i64) {
        warp_to(&mut self.svm, ts);
    }

    pub fn user(&mut self, tokens: u64) -> User {
        let kp = Keypair::new();
        self.svm.airdrop(&kp.pubkey(), 10_000_000_000).unwrap();
        let ata = create_token_account(&mut self.svm, &self.payer, &self.mint, &kp.pubkey());
        if tokens > 0 {
            let (mint, auth) = (self.mint, self.mint_authority.insecure_clone());
            mint_to(&mut self.svm, &self.payer, &mint, &ata, &auth, tokens);
        }
        User { kp, ata }
    }

    pub fn project(&self) -> Project {
        fetch(&self.svm, &self.project)
    }

    pub fn schedule(&self, key: &Pubkey) -> Schedule {
        fetch(&self.svm, key)
    }

    pub fn pool(&self) -> StakePool {
        fetch(&self.svm, &stake_pool_pda(&self.project))
    }

    pub fn position(&self, schedule: &Pubkey) -> StakePosition {
        fetch(&self.svm, &stake_pda(schedule))
    }

    pub fn listing(&self, schedule: &Pubkey) -> Listing {
        fetch(&self.svm, &listing_pda(schedule))
    }

    pub fn balance(&self, account: &Pubkey) -> u64 {
        balance(&self.svm, account)
    }

    // ---------- instructions ----------

    pub fn create_project_ix(&self, admin: &Pubkey, mint: &Pubkey) -> Instruction {
        let project = project_pda(mint, admin);
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CreateProject {
                payer: self.payer.pubkey(),
                admin: *admin,
                project,
                mint: *mint,
                vault: vault_pda(&project),
                treasury: self.treasury,
                token_program: self.token_program,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::CreateProject {},
        )
    }

    pub fn fund_ix(&self, funder: &Pubkey, source: &Pubkey, amount: u64) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::FundVault {
                funder: *funder,
                project: self.project,
                mint: self.mint,
                vault: self.vault,
                source: *source,
                token_program: self.token_program,
            },
            &tidelock_vesting::instruction::FundVault { amount },
        )
    }

    pub fn fund(&mut self, amount: u64) {
        let ix = self.fund_ix(&self.admin.pubkey(), &self.admin_ata, amount);
        let admin = self.admin.insecure_clone();
        ok(self.send(&[ix], &[&admin]));
    }

    pub fn withdraw_ix(&self, admin: &Pubkey, dest: &Pubkey, amount: u64) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::WithdrawUnallocated {
                admin: *admin,
                project: self.project,
                mint: self.mint,
                vault: self.vault,
                destination: *dest,
                token_program: self.token_program,
            },
            &tidelock_vesting::instruction::WithdrawUnallocated { amount },
        )
    }

    pub fn create_schedule_ix(&self, admin: &Pubkey, args: ScheduleArgs) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CreateSchedule {
                payer: self.payer.pubkey(),
                admin: *admin,
                project: self.project,
                schedule: schedule_pda(&self.project, &args.beneficiary, args.id),
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::CreateSchedule { args },
        )
    }

    /// Funds the vault and creates a schedule; returns its address.
    pub fn schedule_for(&mut self, args: ScheduleArgs) -> Pubkey {
        self.fund(args.total);
        let key = schedule_pda(&self.project, &args.beneficiary, args.id);
        let ix = self.create_schedule_ix(&self.admin.pubkey(), args);
        let admin = self.admin.insecure_clone();
        ok(self.send(&[ix], &[&admin]));
        key
    }

    pub fn create_schedules_ix(&self, args: Vec<ScheduleArgs>, accounts: &[Pubkey]) -> Instruction {
        let mut ix = build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CreateSchedules {
                payer: self.payer.pubkey(),
                admin: self.admin.pubkey(),
                project: self.project,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::CreateSchedules { args },
        );
        ix.accounts
            .extend(accounts.iter().map(|k| AccountMeta::new(*k, false)));
        ix
    }

    pub fn create_funded_ix(
        &self,
        funder: &Pubkey,
        source: &Pubkey,
        args: ScheduleArgs,
    ) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CreateFundedSchedule {
                payer: self.payer.pubkey(),
                funder: *funder,
                project: self.project,
                mint: self.mint,
                vault: self.vault,
                source: *source,
                schedule: schedule_pda(&self.project, &args.beneficiary, args.id),
                token_program: self.token_program,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::CreateFundedSchedule { args },
        )
    }

    pub fn claim_ix(&self, beneficiary: &Pubkey, schedule: &Pubkey, dest: &Pubkey) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::Claim {
                beneficiary: *beneficiary,
                project: self.project,
                schedule: *schedule,
                mint: self.mint,
                vault: self.vault,
                destination: *dest,
                token_program: self.token_program,
            },
            &tidelock_vesting::instruction::Claim {},
        )
    }

    pub fn claim(&mut self, user: &User, schedule: &Pubkey) -> TxResult {
        let ix = self.claim_ix(&user.key(), schedule, &user.ata);
        let kp = user.kp.insecure_clone();
        self.send(&[ix], &[&kp])
    }

    /// `stake`: `(stake owner, reward destination)` when the schedule has a
    /// stake position.
    pub fn revoke_ix(
        &self,
        admin: &Pubkey,
        schedule: &Pubkey,
        stake: Option<(&Pubkey, &Pubkey)>,
    ) -> Instruction {
        let (stake_pool, stake_position, reward_vault, reward_destination, stake_owner) =
            match stake {
                Some((owner, dest)) => (
                    Some(stake_pool_pda(&self.project)),
                    Some(stake_pda(schedule)),
                    Some(reward_vault_pda(&self.project)),
                    Some(*dest),
                    Some(*owner),
                ),
                None => (None, None, None, None, None),
            };
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::Revoke {
                admin: *admin,
                project: self.project,
                schedule: *schedule,
                mint: self.mint,
                vault: self.vault,
                treasury: self.treasury,
                token_program: self.token_program,
                stake_pool,
                stake_position,
                reward_vault,
                reward_destination,
                stake_owner,
            },
            &tidelock_vesting::instruction::Revoke {},
        )
    }

    pub fn revoke(&mut self, schedule: &Pubkey) -> TxResult {
        let ix = self.revoke_ix(&self.admin.pubkey(), schedule, None);
        let admin = self.admin.insecure_clone();
        self.send(&[ix], &[&admin])
    }

    pub fn close_ix(&self, schedule: &Pubkey, rent_payer: &Pubkey) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CloseSchedule {
                schedule: *schedule,
                rent_payer: *rent_payer,
            },
            &tidelock_vesting::instruction::CloseSchedule {},
        )
    }

    pub fn update_admin_ix(&self, admin: &Pubkey, new_admin: Pubkey) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::UpdateAdmin {
                admin: *admin,
                project: self.project,
            },
            &tidelock_vesting::instruction::UpdateAdmin { new_admin },
        )
    }

    pub fn accept_admin_ix(&self, new_admin: &Pubkey) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::AcceptAdmin {
                new_admin: *new_admin,
                project: self.project,
            },
            &tidelock_vesting::instruction::AcceptAdmin {},
        )
    }

    // ---------- staking ----------

    pub fn init_pool(&mut self, rate: u64, max_lock: u64, max_mult: u16) -> TxResult {
        let ix = build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::InitStakePool {
                payer: self.payer.pubkey(),
                admin: self.admin.pubkey(),
                project: self.project,
                mint: self.mint,
                stake_pool: stake_pool_pda(&self.project),
                reward_vault: reward_vault_pda(&self.project),
                token_program: self.token_program,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::InitStakePool {
                reward_rate: rate,
                max_lock_secs: max_lock,
                max_multiplier_bps: max_mult,
            },
        );
        let admin = self.admin.insecure_clone();
        self.send(&[ix], &[&admin])
    }

    pub fn fund_rewards(&mut self, amount: u64) -> TxResult {
        let ix = build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::FundRewards {
                funder: self.admin.pubkey(),
                project: self.project,
                stake_pool: stake_pool_pda(&self.project),
                mint: self.mint,
                reward_vault: reward_vault_pda(&self.project),
                source: self.admin_ata,
                token_program: self.token_program,
            },
            &tidelock_vesting::instruction::FundRewards { amount },
        );
        let admin = self.admin.insecure_clone();
        self.send(&[ix], &[&admin])
    }

    pub fn set_rate(&mut self, rate: u64) -> TxResult {
        let ix = build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::SetRewardRate {
                admin: self.admin.pubkey(),
                project: self.project,
                stake_pool: stake_pool_pda(&self.project),
            },
            &tidelock_vesting::instruction::SetRewardRate { reward_rate: rate },
        );
        let admin = self.admin.insecure_clone();
        self.send(&[ix], &[&admin])
    }

    pub fn stake_ix(
        &self,
        beneficiary: &Pubkey,
        schedule: &Pubkey,
        amount: u64,
        lock_secs: u64,
    ) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::Stake {
                beneficiary: *beneficiary,
                project: self.project,
                schedule: *schedule,
                stake_pool: stake_pool_pda(&self.project),
                stake_position: stake_pda(schedule),
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::Stake { amount, lock_secs },
        )
    }

    pub fn stake(
        &mut self,
        user: &User,
        schedule: &Pubkey,
        amount: u64,
        lock_secs: u64,
    ) -> TxResult {
        let ix = self.stake_ix(&user.key(), schedule, amount, lock_secs);
        let kp = user.kp.insecure_clone();
        self.send(&[ix], &[&kp])
    }

    pub fn unstake_ix(&self, beneficiary: &Pubkey, schedule: &Pubkey, amount: u64) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::Unstake {
                beneficiary: *beneficiary,
                project: self.project,
                schedule: *schedule,
                stake_pool: stake_pool_pda(&self.project),
                stake_position: stake_pda(schedule),
            },
            &tidelock_vesting::instruction::Unstake { amount },
        )
    }

    pub fn unstake(&mut self, user: &User, schedule: &Pubkey, amount: u64) -> TxResult {
        let ix = self.unstake_ix(&user.key(), schedule, amount);
        let kp = user.kp.insecure_clone();
        self.send(&[ix], &[&kp])
    }

    pub fn claim_rewards_ix(
        &self,
        owner: &Pubkey,
        schedule: &Pubkey,
        dest: &Pubkey,
    ) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::ClaimRewards {
                owner: *owner,
                project: self.project,
                stake_pool: stake_pool_pda(&self.project),
                stake_position: stake_pda(schedule),
                schedule: *schedule,
                mint: self.mint,
                reward_vault: reward_vault_pda(&self.project),
                destination: *dest,
                token_program: self.token_program,
            },
            &tidelock_vesting::instruction::ClaimRewards {},
        )
    }

    pub fn claim_rewards(&mut self, user: &User, schedule: &Pubkey) -> TxResult {
        let ix = self.claim_rewards_ix(&user.key(), schedule, &user.ata);
        let kp = user.kp.insecure_clone();
        self.send(&[ix], &[&kp])
    }

    // ---------- OTC ----------

    pub fn list_ix(
        &self,
        seller: &Pubkey,
        schedule: &Pubkey,
        quote_mint: &Pubkey,
        price: u64,
        expiry: i64,
    ) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::List {
                beneficiary: *seller,
                schedule: *schedule,
                listing: listing_pda(schedule),
                quote_mint: *quote_mint,
                system_program: anchor_lang::system_program::ID,
            },
            &tidelock_vesting::instruction::List {
                price,
                expiry_ts: expiry,
            },
        )
    }

    pub fn cancel_listing_ix(&self, seller: &Pubkey, schedule: &Pubkey) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::CancelListing {
                seller: *seller,
                schedule: *schedule,
                listing: listing_pda(schedule),
            },
            &tidelock_vesting::instruction::CancelListing {},
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn buy_ix(
        &self,
        buyer: &Pubkey,
        schedule: &Pubkey,
        seller: &Pubkey,
        quote_mint: &Pubkey,
        buyer_quote: &Pubkey,
        seller_quote: &Pubkey,
        quote_program: Pubkey,
        price: u64,
    ) -> Instruction {
        build(
            tidelock_vesting::ID,
            &tidelock_vesting::accounts::Buy {
                buyer: *buyer,
                schedule: *schedule,
                listing: listing_pda(schedule),
                seller: *seller,
                quote_mint: *quote_mint,
                buyer_quote: *buyer_quote,
                seller_quote: *seller_quote,
                stake_position: stake_pda(schedule),
                quote_token_program: quote_program,
            },
            &tidelock_vesting::instruction::Buy {
                expected_price: price,
            },
        )
    }

    // ---------- invariants ----------

    /// Checks the vault and accounting invariants over the given schedules
    /// (which must be every live schedule of the project).
    #[track_caller]
    pub fn check_invariants(&self, schedules: &[Pubkey]) {
        let p = self.project();
        let vault = self.balance(&self.vault);
        assert!(
            u128::from(vault) >= u128::from(p.unallocated) + u128::from(p.obligated),
            "vault {vault} < unallocated {} + obligated {}",
            p.unallocated,
            p.obligated
        );
        let now = self.now();
        let mut owed: u128 = 0;
        for k in schedules {
            if !exists(&self.svm, k) {
                continue;
            }
            let s = self.schedule(k);
            let vested = s.vested_at(now);
            assert!(
                s.released <= vested,
                "released {} > vested {vested}",
                s.released
            );
            assert!(vested <= s.total - s.clawed_back, "vested > total - clawed");
            assert!(s.staked <= s.remaining(), "staked > remaining");
            if s.revoked_at != 0 {
                assert_eq!(s.staked, 0, "revoked schedule still staked");
            }
            owed += u128::from(s.remaining());
        }
        assert_eq!(owed, u128::from(p.obligated), "Σ remaining != obligated");
        if exists(&self.svm, &stake_pool_pda(&self.project)) {
            let pool = self.pool();
            assert!(pool.rewards_paid <= pool.rewards_emitted);
            assert!(pool.rewards_emitted <= pool.rewards_funded);
            let rv = self.balance(&reward_vault_pda(&self.project));
            assert!(u128::from(rv) >= u128::from(pool.rewards_funded - pool.rewards_paid));
        }
    }
}
