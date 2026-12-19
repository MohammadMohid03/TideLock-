//! # Tidelock voter
//!
//! SPL Governance (Realms) voter-weight plugin. Voting power comes from
//! tokens still locked in `tidelock_vesting`:
//!
//! `weight = Σ (remaining − staked) + Σ staked × lock multiplier`
//!
//! so investors vote with their locked allocation, and locking a stake for
//! longer gives more say. The program writes the standard
//! `VoterWeightRecord` (spl-governance-addin-api layout), which expires in
//! the slot it was written: clients put `update_voter_weight_record` in the
//! same transaction as the governance instruction that reads it.

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;
use anchor_spl::token_interface::Mint;
use tidelock_vesting::state::{Project, Schedule, StakePosition};

pub mod realm;

declare_id!("77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi");

pub const REGISTRAR_SEED: &[u8] = b"registrar";
pub const VOTER_WEIGHT_SEED: &[u8] = b"voter-weight-record";
/// Most schedules and stake positions one update may read.
pub const MAX_INPUT_ACCOUNTS: usize = 20;

/// Plugin configuration for one realm and governing mint.
#[account]
#[derive(InitSpace, Debug)]
pub struct Registrar {
    pub governance_program_id: Pubkey,
    pub realm: Pubkey,
    pub governing_token_mint: Pubkey,
    pub vesting_project: Pubkey,
    pub bump: u8,
}

/// Action a voter weight was computed for (spl-governance-addin-api).
#[derive(AnchorSerialize, AnchorDeserialize, InitSpace, Clone, Copy, Debug, PartialEq, Eq)]
pub enum VoterWeightAction {
    CastVote,
    CommentProposal,
    CreateGovernance,
    CreateProposal,
    SignOffProposal,
}

/// The addin-api record; the Anchor discriminator of an account named
/// `VoterWeightRecord` is exactly the one spl-governance expects.
#[account]
#[derive(InitSpace, Debug)]
pub struct VoterWeightRecord {
    pub realm: Pubkey,
    pub governing_token_mint: Pubkey,
    pub governing_token_owner: Pubkey,
    pub voter_weight: u64,
    pub voter_weight_expiry: Option<u64>,
    pub weight_action: Option<VoterWeightAction>,
    pub weight_action_target: Option<Pubkey>,
    pub reserved: [u8; 8],
}

#[error_code]
pub enum VoterError {
    #[msg("Account is not a realm of the governance program")]
    InvalidRealm,
    #[msg("Signer is not the realm authority")]
    NotRealmAuthority,
    #[msg("Mint is not the realm's community or council mint")]
    MintNotInRealm,
    #[msg("Vesting project is for another mint")]
    ProjectMintMismatch,
    #[msg("Input accounts must be unique and in ascending order")]
    UnsortedInputs,
    #[msg("Too many input accounts")]
    TooManyInputs,
    #[msg("Account is not a Tidelock schedule or stake position")]
    InvalidInput,
    #[msg("Schedule belongs to another project or owner")]
    ForeignSchedule,
    #[msg("Stake position does not match a schedule passed in")]
    OrphanStake,
    #[msg("Arithmetic overflow")]
    MathOverflow,
}

#[event]
pub struct VoterWeightUpdated {
    pub owner: Pubkey,
    pub weight: u64,
    pub schedules: u8,
}

#[program]
pub mod tidelock_voter {
    use super::*;

    /// Links a realm's governing mint to a Tidelock vesting project. Only
    /// the realm authority may do this.
    pub fn create_registrar(ctx: Context<CreateRegistrar>) -> Result<()> {
        let a = &ctx.accounts;
        require_keys_eq!(
            *a.realm.owner,
            a.governance_program.key(),
            VoterError::InvalidRealm
        );
        let info = {
            let data = a.realm.try_borrow_data()?;
            realm::parse_realm(&data).ok_or(VoterError::InvalidRealm)?
        };
        require!(
            info.authority == Some(a.realm_authority.key()),
            VoterError::NotRealmAuthority
        );
        let mint = a.governing_token_mint.key();
        require!(
            info.community_mint == mint || info.council_mint == Some(mint),
            VoterError::MintNotInRealm
        );
        require_keys_eq!(
            a.vesting_project.mint,
            mint,
            VoterError::ProjectMintMismatch
        );
        let registrar = Registrar {
            governance_program_id: a.governance_program.key(),
            realm: a.realm.key(),
            governing_token_mint: mint,
            vesting_project: a.vesting_project.key(),
            bump: ctx.bumps.registrar,
        };
        ctx.accounts.registrar.set_inner(registrar);
        Ok(())
    }

    /// Creates an owner's (empty) voter weight record.
    pub fn create_voter_weight_record(
        ctx: Context<CreateVoterWeightRecord>,
        owner: Pubkey,
    ) -> Result<()> {
        let r = &ctx.accounts.registrar;
        let record = VoterWeightRecord {
            realm: r.realm,
            governing_token_mint: r.governing_token_mint,
            governing_token_owner: owner,
            voter_weight: 0,
            voter_weight_expiry: Some(0),
            weight_action: None,
            weight_action_target: None,
            reserved: [0; 8],
        };
        ctx.accounts.voter_weight_record.set_inner(record);
        Ok(())
    }

    /// Recomputes the owner's weight from their schedules and stake
    /// positions (remaining accounts, strictly ascending by address). Valid
    /// for the current slot only.
    pub fn update_voter_weight_record<'info>(
        ctx: Context<'info, UpdateVoterWeightRecord<'info>>,
    ) -> Result<()> {
        let inputs = ctx.remaining_accounts;
        require!(
            inputs.len() <= MAX_INPUT_ACCOUNTS,
            VoterError::TooManyInputs
        );
        for w in inputs.windows(2) {
            require!(w[0].key() < w[1].key(), VoterError::UnsortedInputs);
        }
        let registrar = &ctx.accounts.registrar;
        let owner = ctx.accounts.voter_weight_record.governing_token_owner;

        let mut schedules: Vec<(Pubkey, u64)> = Vec::new(); // (key, staked)
        let mut positions: Vec<StakePosition> = Vec::new();
        let mut weight: u128 = 0;
        for info in inputs {
            require_keys_eq!(*info.owner, tidelock_vesting::ID, VoterError::InvalidInput);
            let data = info.try_borrow_data()?;
            if data.starts_with(Schedule::DISCRIMINATOR) {
                let s = Schedule::try_deserialize(&mut &data[..])?;
                require!(
                    s.project == registrar.vesting_project && s.beneficiary == owner,
                    VoterError::ForeignSchedule
                );
                let unstaked = s.remaining().saturating_sub(s.staked);
                weight = weight
                    .checked_add(u128::from(unstaked))
                    .ok_or(VoterError::MathOverflow)?;
                schedules.push((info.key(), s.staked));
            } else if data.starts_with(StakePosition::DISCRIMINATOR) {
                positions.push(StakePosition::try_deserialize(&mut &data[..])?);
            } else {
                return err!(VoterError::InvalidInput);
            }
        }
        for p in &positions {
            let matched = schedules
                .iter()
                .any(|(k, staked)| *k == p.schedule && *staked == p.amount);
            require!(matched && p.owner == owner, VoterError::OrphanStake);
            weight = weight
                .checked_add(p.weight)
                .ok_or(VoterError::MathOverflow)?;
        }
        let weight = u64::try_from(weight).map_err(|_| VoterError::MathOverflow)?;

        let record = &mut ctx.accounts.voter_weight_record;
        record.voter_weight = weight;
        record.voter_weight_expiry = Some(Clock::get()?.slot);
        record.weight_action = None;
        record.weight_action_target = None;
        emit!(VoterWeightUpdated {
            owner,
            weight,
            schedules: u8::try_from(schedules.len()).unwrap_or(u8::MAX),
        });
        Ok(())
    }
}

#[derive(Accounts)]
pub struct CreateRegistrar<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub realm_authority: Signer<'info>,
    /// CHECK: owner and layout checked in the handler.
    pub realm: UncheckedAccount<'info>,
    /// CHECK: the SPL Governance program instance that owns the realm.
    #[account(executable)]
    pub governance_program: UncheckedAccount<'info>,
    pub governing_token_mint: Box<InterfaceAccount<'info, Mint>>,
    pub vesting_project: Box<Account<'info, Project>>,
    #[account(
        init,
        payer = payer,
        space = 8 + Registrar::INIT_SPACE,
        seeds = [REGISTRAR_SEED, realm.key().as_ref(), governing_token_mint.key().as_ref()],
        bump,
    )]
    pub registrar: Box<Account<'info, Registrar>>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
#[instruction(owner: Pubkey)]
pub struct CreateVoterWeightRecord<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub registrar: Box<Account<'info, Registrar>>,
    #[account(
        init,
        payer = payer,
        space = 8 + VoterWeightRecord::INIT_SPACE,
        seeds = [
            VOTER_WEIGHT_SEED,
            registrar.realm.as_ref(),
            registrar.governing_token_mint.as_ref(),
            owner.as_ref(),
        ],
        bump,
    )]
    pub voter_weight_record: Box<Account<'info, VoterWeightRecord>>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct UpdateVoterWeightRecord<'info> {
    pub registrar: Box<Account<'info, Registrar>>,
    #[account(
        mut,
        seeds = [
            VOTER_WEIGHT_SEED,
            registrar.realm.as_ref(),
            registrar.governing_token_mint.as_ref(),
            voter_weight_record.governing_token_owner.as_ref(),
        ],
        bump,
    )]
    pub voter_weight_record: Box<Account<'info, VoterWeightRecord>>,
}
