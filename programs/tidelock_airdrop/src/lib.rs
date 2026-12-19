//! # Tidelock airdrop
//!
//! Merkle distributor. The admin funds a vault and publishes a Merkle root
//! of `(index, claimant, amount)` leaves; each claimant proves their leaf
//! once. Claims either pay out at once or call `tidelock_vesting` (CPI) to
//! create a vesting schedule for the claimer, funded from the airdrop vault.
//!
//! Claim status is one bit per leaf in a bitmap account (10,000 claims ≈
//! 1.3 KB of rent instead of 10,000 receipt accounts).

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{self, CloseAccount, Mint, TokenAccount, TokenInterface};
use solana_sha256_hasher::hashv;
use tidelock_vesting::math::ScheduleKind;
use tidelock_vesting::program::TidelockVesting;
use tidelock_vesting::state::{Project, ScheduleArgs};

pub mod merkle;

declare_id!("CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw");

pub const DISTRIBUTOR_SEED: &[u8] = b"distributor";
pub const DISTRIBUTOR_VAULT_SEED: &[u8] = b"distributor_vault";
pub const BITMAP_SEED: &[u8] = b"claims";
/// Bitmap header: discriminator (8) + distributor (32).
pub const BITMAP_HEADER: usize = 8 + 32;
/// Most claims per distributor (bitmap stays under the 10 KB CPI limit).
pub const MAX_CLAIMS: u32 = 80_000;

/// Vesting terms applied to every claim of a vesting airdrop.
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, Debug, PartialEq, Eq)]
pub struct VestingTerms {
    pub start_ts: i64,
    pub cliff_ts: i64,
    pub end_ts: i64,
    pub period_secs: u64,
}

#[account]
#[derive(InitSpace, Debug)]
pub struct Distributor {
    pub admin: Pubkey,
    pub mint: Pubkey,
    pub token_program: Pubkey,
    pub vault: Pubkey,
    pub bitmap: Pubkey,
    pub id: u64,
    pub merkle_root: [u8; 32],
    pub max_claims: u32,
    pub num_claimed: u32,
    /// Tokens that arrived in the vault (net of transfer fees).
    pub funded: u64,
    /// Sum of claimed leaf amounts (`≤ funded`).
    pub total_claimed: u64,
    /// After this the admin may close and recover the rest.
    pub close_ts: i64,
    /// Vesting project for vesting airdrops; `Pubkey::default()` = instant.
    pub vesting_project: Pubkey,
    pub vesting: VestingTerms,
    pub bump: u8,
}

impl Distributor {
    fn seeds(&self) -> [&[u8]; 5] {
        [
            DISTRIBUTOR_SEED,
            self.admin.as_ref(),
            self.mint.as_ref(),
            // Little-endian on SBF, matching `id.to_le_bytes()` in the seeds.
            bytemuck::bytes_of(&self.id),
            std::slice::from_ref(&self.bump),
        ]
    }

    pub fn is_vesting(&self) -> bool {
        self.vesting_project != Pubkey::default()
    }
}

/// Bitmap account header (claim bits follow it).
#[account(zero_copy)]
pub struct ClaimBitmap {
    pub distributor: Pubkey,
}

/// Schedule id a vesting claim gets: first 8 bytes of
/// sha256(distributor ‖ index). Deterministic, so clients can derive the
/// schedule address.
pub fn schedule_id(distributor: &Pubkey, index: u64) -> u64 {
    let h = hashv(&[distributor.as_ref(), &index.to_le_bytes()]).to_bytes();
    let mut b = [0u8; 8];
    b.copy_from_slice(&h[..8]);
    u64::from_le_bytes(b)
}

#[error_code]
pub enum AirdropError {
    #[msg("Invalid Merkle proof")]
    InvalidProof,
    #[msg("Already claimed")]
    AlreadyClaimed,
    #[msg("Index is outside the distributor")]
    IndexOutOfRange,
    #[msg("Claims would exceed the funded amount")]
    ExceedsFunding,
    #[msg("Distributor settings are invalid")]
    InvalidSettings,
    #[msg("Distributor cannot be closed yet")]
    TooEarlyToClose,
    #[msg("Vesting accounts are required for this distributor")]
    VestingAccountsRequired,
    #[msg("Vesting project does not match")]
    WrongVestingProject,
    #[msg("Arithmetic overflow")]
    MathOverflow,
    #[msg("A destination token account is required for this distributor")]
    DestinationRequired,
}

#[event]
pub struct DistributorCreated {
    pub distributor: Pubkey,
    pub mint: Pubkey,
    pub funded: u64,
    pub max_claims: u32,
    pub vesting: bool,
}

#[event]
pub struct AirdropClaimed {
    pub distributor: Pubkey,
    pub index: u64,
    pub claimant: Pubkey,
    pub amount: u64,
    pub vested: bool,
}

#[event]
pub struct DistributorClosed {
    pub distributor: Pubkey,
    pub returned: u64,
}

#[program]
pub mod tidelock_airdrop {
    use super::*;

    /// Creates and funds a distributor. Pass `vesting_project` (and terms)
    /// to make every claim a vesting schedule in that project.
    pub fn create_distributor(
        ctx: Context<CreateDistributor>,
        id: u64,
        merkle_root: [u8; 32],
        max_total: u64,
        max_claims: u32,
        close_ts: i64,
        vesting: Option<VestingTerms>,
    ) -> Result<()> {
        require!(
            max_total > 0 && (1..=MAX_CLAIMS).contains(&max_claims),
            AirdropError::InvalidSettings
        );
        require!(
            close_ts > Clock::get()?.unix_timestamp,
            AirdropError::InvalidSettings
        );
        tidelock_vesting::token::check_mint(&ctx.accounts.mint)?;
        let a = &mut *ctx.accounts;
        let (vesting_project, terms) = match (vesting, a.vesting_project.as_ref()) {
            (Some(t), Some(p)) => {
                require_keys_eq!(p.mint, a.mint.key(), AirdropError::WrongVestingProject);
                require!(
                    tidelock_vesting::math::validate_linear(
                        t.start_ts,
                        t.cliff_ts,
                        t.end_ts,
                        t.period_secs
                    ),
                    AirdropError::InvalidSettings
                );
                (p.key(), t)
            }
            (None, None) => (
                Pubkey::default(),
                VestingTerms {
                    start_ts: 0,
                    cliff_ts: 0,
                    end_ts: 0,
                    period_secs: 0,
                },
            ),
            _ => return err!(AirdropError::VestingAccountsRequired),
        };
        let funded = tidelock_vesting::token::deposit_measured(
            &a.token_program,
            &a.source,
            &mut a.vault,
            &a.mint,
            &a.admin.to_account_info(),
            max_total,
        )?;
        a.bitmap.load_init()?.distributor = a.distributor.key();
        a.distributor.set_inner(Distributor {
            admin: a.admin.key(),
            mint: a.mint.key(),
            token_program: a.token_program.key(),
            vault: a.vault.key(),
            bitmap: a.bitmap.key(),
            id,
            merkle_root,
            max_claims,
            num_claimed: 0,
            funded,
            total_claimed: 0,
            close_ts,
            vesting_project,
            vesting: terms,
            bump: ctx.bumps.distributor,
        });
        emit!(DistributorCreated {
            distributor: a.distributor.key(),
            mint: a.mint.key(),
            funded,
            max_claims,
            vesting: vesting_project != Pubkey::default(),
        });
        Ok(())
    }

    /// Claims leaf `index`. Instant airdrops pay `destination`; vesting
    /// airdrops create the claimant's schedule (the claimant pays its rent).
    pub fn claim<'info>(
        ctx: Context<'info, ClaimAirdrop<'info>>,
        index: u64,
        amount: u64,
        proof: Vec<[u8; 32]>,
    ) -> Result<()> {
        let a = &mut *ctx.accounts;
        let d = &a.distributor;
        require!(
            index < u64::from(d.max_claims),
            AirdropError::IndexOutOfRange
        );
        require!(
            merkle::verify(
                &proof,
                &d.merkle_root,
                merkle::leaf(index, &a.claimant.key(), amount)
            ),
            AirdropError::InvalidProof
        );

        // Claim bit.
        {
            let info = a.bitmap.to_account_info();
            let mut data = info.try_borrow_mut_data()?;
            let byte = BITMAP_HEADER
                + usize::try_from(index / 8).map_err(|_| AirdropError::IndexOutOfRange)?;
            let bit = 1u8 << (index % 8);
            let slot = data.get_mut(byte).ok_or(AirdropError::IndexOutOfRange)?;
            require!(*slot & bit == 0, AirdropError::AlreadyClaimed);
            *slot |= bit;
        }
        let total = d
            .total_claimed
            .checked_add(amount)
            .ok_or(AirdropError::MathOverflow)?;
        require!(total <= d.funded, AirdropError::ExceedsFunding);
        a.distributor.total_claimed = total;
        a.distributor.num_claimed = a
            .distributor
            .num_claimed
            .checked_add(1)
            .ok_or(AirdropError::MathOverflow)?;

        let d = &a.distributor;
        let seeds = d.seeds();
        let vested = d.is_vesting();
        if vested {
            let (Some(program), Some(project), Some(vvault), Some(schedule)) = (
                a.vesting_program.as_ref(),
                a.vesting_project.as_ref(),
                a.vesting_vault.as_ref(),
                a.schedule.as_ref(),
            ) else {
                return err!(AirdropError::VestingAccountsRequired);
            };
            require_keys_eq!(
                project.key(),
                d.vesting_project,
                AirdropError::WrongVestingProject
            );
            let t = d.vesting;
            let args = ScheduleArgs {
                beneficiary: a.claimant.key(),
                id: schedule_id(&d.key(), index),
                total: amount,
                kind: ScheduleKind::Linear,
                start_ts: t.start_ts,
                cliff_ts: t.cliff_ts,
                end_ts: t.end_ts,
                period_secs: t.period_secs,
                milestones: vec![],
                revocable: false,
            };
            tidelock_vesting::cpi::create_funded_schedule(
                CpiContext::new_with_signer(
                    program.key(),
                    tidelock_vesting::cpi::accounts::CreateFundedSchedule {
                        payer: a.claimant.to_account_info(),
                        funder: d.to_account_info(),
                        project: project.to_account_info(),
                        mint: a.mint.to_account_info(),
                        vault: vvault.to_account_info(),
                        source: a.vault.to_account_info(),
                        schedule: schedule.to_account_info(),
                        token_program: a.token_program.to_account_info(),
                        system_program: a.system_program.to_account_info(),
                    },
                    &[&seeds],
                ),
                args,
            )?;
        } else {
            let dest = a
                .destination
                .as_ref()
                .ok_or(AirdropError::DestinationRequired)?;
            tidelock_vesting::token::transfer_signed(
                &a.token_program,
                &a.vault,
                dest,
                &a.mint,
                &d.to_account_info(),
                &seeds,
                amount,
            )?;
        }
        emit!(AirdropClaimed {
            distributor: d.key(),
            index,
            claimant: a.claimant.key(),
            amount,
            vested,
        });
        Ok(())
    }

    /// After `close_ts` the admin recovers unclaimed tokens and all rent.
    pub fn close_distributor(ctx: Context<CloseDistributor>) -> Result<()> {
        let a = &mut *ctx.accounts;
        require!(
            Clock::get()?.unix_timestamp >= a.distributor.close_ts,
            AirdropError::TooEarlyToClose
        );
        let d = &a.distributor;
        let seeds = d.seeds();
        let returned = a.vault.amount;
        tidelock_vesting::token::transfer_signed(
            &a.token_program,
            &a.vault,
            &a.destination,
            &a.mint,
            &d.to_account_info(),
            &seeds,
            returned,
        )?;
        token_interface::close_account(CpiContext::new_with_signer(
            a.token_program.key(),
            CloseAccount {
                account: a.vault.to_account_info(),
                destination: a.admin.to_account_info(),
                authority: d.to_account_info(),
            },
            &[&seeds],
        ))?;
        emit!(DistributorClosed {
            distributor: d.key(),
            returned,
        });
        Ok(())
    }
}

#[derive(Accounts)]
#[instruction(id: u64, merkle_root: [u8; 32], max_total: u64, max_claims: u32)]
pub struct CreateDistributor<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(mint::token_program = token_program)]
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(
        init,
        payer = admin,
        space = 8 + Distributor::INIT_SPACE,
        seeds = [DISTRIBUTOR_SEED, admin.key().as_ref(), mint.key().as_ref(), &id.to_le_bytes()],
        bump,
    )]
    pub distributor: Box<Account<'info, Distributor>>,
    #[account(
        init,
        payer = admin,
        seeds = [DISTRIBUTOR_VAULT_SEED, distributor.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = distributor,
        token::token_program = token_program,
    )]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        init,
        payer = admin,
        space = BITMAP_HEADER + (max_claims as usize).div_ceil(8),
        seeds = [BITMAP_SEED, distributor.key().as_ref()],
        bump,
    )]
    pub bitmap: AccountLoader<'info, ClaimBitmap>,
    #[account(mut, token::mint = mint, token::authority = admin, token::token_program = token_program)]
    pub source: Box<InterfaceAccount<'info, TokenAccount>>,
    /// Required for vesting airdrops.
    pub vesting_project: Option<Box<Account<'info, Project>>>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct ClaimAirdrop<'info> {
    #[account(mut)]
    pub claimant: Signer<'info>,
    #[account(mut, has_one = mint, has_one = vault, has_one = bitmap, has_one = token_program)]
    pub distributor: Box<Account<'info, Distributor>>,
    #[account(mut)]
    pub bitmap: AccountLoader<'info, ClaimBitmap>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    /// Instant airdrops: where the tokens go.
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub destination: Option<Box<InterfaceAccount<'info, TokenAccount>>>,
    /// Vesting airdrops: the vesting program and accounts.
    pub vesting_program: Option<Program<'info, TidelockVesting>>,
    #[account(mut)]
    pub vesting_project: Option<Box<Account<'info, Project>>>,
    /// CHECK: the vesting project's vault; checked by tidelock_vesting.
    #[account(mut)]
    pub vesting_vault: Option<UncheckedAccount<'info>>,
    /// CHECK: the schedule PDA; created and checked by tidelock_vesting.
    #[account(mut)]
    pub schedule: Option<UncheckedAccount<'info>>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct CloseDistributor<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,
    #[account(
        mut,
        has_one = admin,
        has_one = mint,
        has_one = vault,
        has_one = bitmap,
        has_one = token_program,
        close = admin,
    )]
    pub distributor: Box<Account<'info, Distributor>>,
    #[account(mut, close = admin)]
    pub bitmap: AccountLoader<'info, ClaimBitmap>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}
