//! # Tidelock vesting
//!
//! Token vesting for launches: a project's tokens sit in one program-owned
//! vault and are released to beneficiaries on linear, cliff or milestone
//! schedules. Admins can claw back revocable schedules; beneficiaries can
//! stake their locked tokens for rewards and sell their remaining
//! allocation OTC.
//!
//! Vault rule: `vault balance ≥ unallocated + Σ (total − released −
//! clawed_back)`. Deposits are credited by the measured balance change, so
//! Token-2022 transfer fees never create unbacked obligations.

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;

pub mod error;
pub mod events;
pub mod instructions;
pub mod math;
pub mod state;
pub mod token;

use instructions::*;
use state::ScheduleArgs;

declare_id!("9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL");

#[program]
pub mod tidelock_vesting {
    use super::*;

    /// Creates a project, its vault and records the clawback treasury.
    pub fn create_project(ctx: Context<CreateProject>) -> Result<()> {
        instructions::project::create_project(ctx)
    }

    /// Deposits tokens into the vault as unallocated balance.
    pub fn fund_vault(ctx: Context<FundVault>, amount: u64) -> Result<()> {
        instructions::project::fund_vault(ctx, amount)
    }

    /// Admin withdraws unallocated tokens.
    pub fn withdraw_unallocated(ctx: Context<WithdrawUnallocated>, amount: u64) -> Result<()> {
        instructions::project::withdraw_unallocated(ctx, amount)
    }

    /// Admin changes the clawback treasury.
    pub fn set_treasury(ctx: Context<SetTreasury>) -> Result<()> {
        instructions::project::set_treasury(ctx)
    }

    /// Admin proposes a new admin.
    pub fn update_admin(ctx: Context<UpdateAdmin>, new_admin: Pubkey) -> Result<()> {
        instructions::project::update_admin(ctx, new_admin)
    }

    /// The proposed admin accepts.
    pub fn accept_admin(ctx: Context<AcceptAdmin>) -> Result<()> {
        instructions::project::accept_admin(ctx)
    }

    /// Admin creates one schedule from unallocated tokens.
    pub fn create_schedule(ctx: Context<CreateSchedule>, args: ScheduleArgs) -> Result<()> {
        instructions::schedule::create_schedule(ctx, args)
    }

    /// Admin creates several schedules (PDAs in remaining accounts).
    pub fn create_schedules<'info>(
        ctx: Context<'info, CreateSchedules<'info>>,
        args: Vec<ScheduleArgs>,
    ) -> Result<()> {
        instructions::schedule::create_schedules(ctx, args)
    }

    /// Anyone funds and creates a schedule in one step (used by airdrops).
    pub fn create_funded_schedule(
        ctx: Context<CreateFundedSchedule>,
        args: ScheduleArgs,
    ) -> Result<()> {
        instructions::schedule::create_funded_schedule(ctx, args)
    }

    /// Beneficiary withdraws vested tokens.
    pub fn claim(ctx: Context<Claim>) -> Result<()> {
        instructions::schedule::claim(ctx)
    }

    /// Admin claws back the unvested part of a revocable schedule.
    pub fn revoke(ctx: Context<Revoke>) -> Result<()> {
        instructions::revoke::revoke(ctx)
    }

    /// Closes a schedule with nothing left, refunding its rent.
    pub fn close_schedule(ctx: Context<CloseSchedule>) -> Result<()> {
        instructions::schedule::close_schedule(ctx)
    }

    /// Admin creates the project's stake pool and reward vault.
    pub fn init_stake_pool(
        ctx: Context<InitStakePool>,
        reward_rate: u64,
        max_lock_secs: u64,
        max_multiplier_bps: u16,
    ) -> Result<()> {
        instructions::staking::init_stake_pool(ctx, reward_rate, max_lock_secs, max_multiplier_bps)
    }

    /// Admin changes the reward rate.
    pub fn set_reward_rate(ctx: Context<SetRewardRate>, reward_rate: u64) -> Result<()> {
        instructions::staking::set_reward_rate(ctx, reward_rate)
    }

    /// Anyone deposits staking rewards.
    pub fn fund_rewards(ctx: Context<FundRewards>, amount: u64) -> Result<()> {
        instructions::staking::fund_rewards(ctx, amount)
    }

    /// Beneficiary stakes locked tokens.
    pub fn stake(ctx: Context<Stake>, amount: u64, lock_secs: u64) -> Result<()> {
        instructions::staking::stake(ctx, amount, lock_secs)
    }

    /// Beneficiary unstakes after the lock.
    pub fn unstake(ctx: Context<Unstake>, amount: u64) -> Result<()> {
        instructions::staking::unstake(ctx, amount)
    }

    /// Stake owner withdraws earned rewards.
    pub fn claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
        instructions::staking::claim_rewards(ctx)
    }

    /// Beneficiary lists the schedule for an OTC sale.
    pub fn list(ctx: Context<List>, price: u64, expiry_ts: i64) -> Result<()> {
        instructions::otc::list(ctx, price, expiry_ts)
    }

    /// Seller cancels a listing.
    pub fn cancel_listing(ctx: Context<CancelListing>) -> Result<()> {
        instructions::otc::cancel_listing(ctx)
    }

    /// Buyer pays the seller and becomes the beneficiary.
    pub fn buy(ctx: Context<Buy>, expected_price: u64) -> Result<()> {
        instructions::otc::buy(ctx, expected_price)
    }
}
