//! Clawback. A staked schedule's stake is settled (earned rewards are paid
//! to the beneficiary) and closed in the same instruction, so a revoked
//! schedule never keeps an active stake.

use anchor_lang::prelude::*;
use anchor_lang::AccountsClose;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::error::VestingError;
use crate::instructions::schedule::{apply_revoke, emit_revoked};
use crate::instructions::staking::{pay_rewards, reweigh, settle, update_pool};
use crate::state::{Project, Schedule, StakePool, StakePosition, STAKE_SEED};
use crate::token::{now, transfer_signed};

#[derive(Accounts)]
pub struct Revoke<'info> {
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin, has_one = mint, has_one = vault, has_one = treasury, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project)]
    pub schedule: Box<Account<'info, Schedule>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut)]
    pub treasury: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,

    // Required only when the schedule has a stake position.
    #[account(mut, has_one = project)]
    pub stake_pool: Option<Box<Account<'info, StakePool>>>,
    #[account(
        mut,
        seeds = [STAKE_SEED, schedule.key().as_ref()],
        bump = stake_position.bump,
    )]
    pub stake_position: Option<Box<Account<'info, StakePosition>>>,
    #[account(mut)]
    pub reward_vault: Option<Box<InterfaceAccount<'info, TokenAccount>>>,
    /// Beneficiary's token account for the settled rewards.
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub reward_destination: Option<Box<InterfaceAccount<'info, TokenAccount>>>,
    /// CHECK: receives the stake position's rent; checked against its owner.
    #[account(mut)]
    pub stake_owner: Option<UncheckedAccount<'info>>,
}

pub fn revoke(ctx: Context<Revoke>) -> Result<()> {
    let now = now()?;
    let a = &mut *ctx.accounts;
    let mut rewards_paid = 0;

    match (
        a.stake_pool.as_mut(),
        a.stake_position.as_mut(),
        a.reward_vault.as_ref(),
        a.reward_destination.as_ref(),
        a.stake_owner.as_ref(),
    ) {
        (Some(pool), Some(pos), Some(reward_vault), Some(dest), Some(owner)) => {
            require_keys_eq!(
                pool.reward_vault,
                reward_vault.key(),
                VestingError::StakeAccountsRequired
            );
            require_keys_eq!(pos.owner, owner.key(), VestingError::StakeAccountsRequired);
            require_keys_eq!(dest.owner, pos.owner, VestingError::StakeAccountsRequired);
            update_pool(pool, now)?;
            settle(pool, pos)?;
            let multiplier = pos.multiplier_bps;
            reweigh(pool, pos, 0, multiplier)?;
            rewards_paid = pay_rewards(
                &a.project,
                pool,
                pos,
                reward_vault,
                dest,
                &a.mint,
                &a.token_program,
            )?;
            a.schedule.staked = 0;
            // Closed here rather than with `close =`, which Anchor cannot
            // apply to an optional account that is absent.
            pos.close(owner.to_account_info())?;
        }
        (None, None, None, None, None) => {
            require!(a.schedule.staked == 0, VestingError::StakeAccountsRequired);
        }
        _ => return err!(VestingError::StakeAccountsRequired),
    }

    let clawed = apply_revoke(&mut a.project, &mut a.schedule, now)?;
    let project = &a.project;
    transfer_signed(
        &a.token_program,
        &a.vault,
        &a.treasury,
        &a.mint,
        &project.to_account_info(),
        &project.signer_seeds(),
        clawed,
    )?;
    emit_revoked(a.schedule.key(), &a.schedule, rewards_paid);
    Ok(())
}
