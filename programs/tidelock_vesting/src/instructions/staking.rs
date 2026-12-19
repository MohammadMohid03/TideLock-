//! Staking of locked tokens: tokens stay in the vault, the stake only
//! records weight. Rewards use a reward-per-share accumulator funded from a
//! separate reward vault; emission stops when funding runs out, so rewards
//! assigned never exceed rewards deposited.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::error::VestingError;
use crate::events::{RewardsClaimed, RewardsFunded, Staked, Unstaked};
use crate::math::{self, BPS, REWARD_PRECISION};
use crate::state::{
    Project, Schedule, StakePool, StakePosition, DISCRIMINATOR_LEN, REWARD_VAULT_SEED,
    STAKE_POOL_SEED, STAKE_SEED,
};
use crate::token::{deposit_measured, now, transfer_signed};

/// Highest lock multiplier allowed (5×).
pub const MAX_MULTIPLIER_BPS: u16 = 50_000;

/// Brings the accumulator up to `now`.
pub fn update_pool(pool: &mut StakePool, now: i64) -> Result<()> {
    if now <= pool.last_update_ts {
        return Ok(());
    }
    let dt = now.abs_diff(pool.last_update_ts);
    if pool.total_weight > 0 && pool.reward_rate > 0 {
        let available = pool.rewards_funded.saturating_sub(pool.rewards_emitted);
        let wanted = u128::from(pool.reward_rate).saturating_mul(u128::from(dt));
        let emission = u64::try_from(wanted.min(u128::from(available))).unwrap_or(available);
        if emission > 0 {
            let inc = u128::from(emission)
                .checked_mul(REWARD_PRECISION)
                .ok_or(VestingError::MathOverflow)?
                / pool.total_weight;
            pool.acc_reward_per_share = pool
                .acc_reward_per_share
                .checked_add(inc)
                .ok_or(VestingError::MathOverflow)?;
            pool.rewards_emitted = pool
                .rewards_emitted
                .checked_add(emission)
                .ok_or(VestingError::MathOverflow)?;
        }
    }
    pool.last_update_ts = now;
    Ok(())
}

/// Moves newly accrued rewards into `pending_rewards`.
pub fn settle(pool: &StakePool, pos: &mut StakePosition) -> Result<()> {
    let accrued = math::pending_rewards(pos.weight, pool.acc_reward_per_share, pos.reward_debt)
        .ok_or(VestingError::MathOverflow)?;
    pos.pending_rewards = pos
        .pending_rewards
        .checked_add(accrued)
        .ok_or(VestingError::MathOverflow)?;
    pos.reward_debt = math::reward_debt(pos.weight, pool.acc_reward_per_share)
        .ok_or(VestingError::MathOverflow)?;
    Ok(())
}

/// Sets a position's amount and multiplier, keeping pool totals in step.
/// Call `settle` first.
pub fn reweigh(
    pool: &mut StakePool,
    pos: &mut StakePosition,
    amount: u64,
    multiplier_bps: u16,
) -> Result<()> {
    let weight = math::weighted(amount, multiplier_bps);
    pool.total_weight = pool
        .total_weight
        .checked_sub(pos.weight)
        .and_then(|w| w.checked_add(weight))
        .ok_or(VestingError::MathOverflow)?;
    pool.total_staked = pool
        .total_staked
        .checked_sub(pos.amount)
        .and_then(|s| s.checked_add(amount))
        .ok_or(VestingError::MathOverflow)?;
    pos.amount = amount;
    pos.multiplier_bps = multiplier_bps;
    pos.weight = weight;
    pos.reward_debt =
        math::reward_debt(weight, pool.acc_reward_per_share).ok_or(VestingError::MathOverflow)?;
    Ok(())
}

/// Pays a position's pending rewards from the reward vault.
#[allow(clippy::too_many_arguments)]
pub fn pay_rewards<'info>(
    project: &Account<'info, Project>,
    pool: &mut StakePool,
    pos: &mut StakePosition,
    reward_vault: &InterfaceAccount<'info, TokenAccount>,
    destination: &InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    token_program: &Interface<'info, TokenInterface>,
) -> Result<u64> {
    let amount = pos.pending_rewards;
    if amount == 0 {
        return Ok(0);
    }
    require!(
        reward_vault.amount >= amount,
        VestingError::RewardVaultShort
    );
    pos.pending_rewards = 0;
    pool.rewards_paid = pool
        .rewards_paid
        .checked_add(amount)
        .ok_or(VestingError::MathOverflow)?;
    transfer_signed(
        token_program,
        reward_vault,
        destination,
        mint,
        &project.to_account_info(),
        &project.signer_seeds(),
        amount,
    )?;
    Ok(amount)
}

#[derive(Accounts)]
pub struct InitStakePool<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub admin: Signer<'info>,
    #[account(has_one = admin, has_one = mint, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(
        init,
        payer = payer,
        space = DISCRIMINATOR_LEN + StakePool::INIT_SPACE,
        seeds = [STAKE_POOL_SEED, project.key().as_ref()],
        bump,
    )]
    pub stake_pool: Box<Account<'info, StakePool>>,
    #[account(
        init,
        payer = payer,
        seeds = [REWARD_VAULT_SEED, project.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = project,
        token::token_program = token_program,
    )]
    pub reward_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn init_stake_pool(
    ctx: Context<InitStakePool>,
    reward_rate: u64,
    max_lock_secs: u64,
    max_multiplier_bps: u16,
) -> Result<()> {
    require!(
        (BPS as u16..=MAX_MULTIPLIER_BPS).contains(&max_multiplier_bps),
        VestingError::InvalidStakeSettings
    );
    ctx.accounts.stake_pool.set_inner(StakePool {
        project: ctx.accounts.project.key(),
        reward_vault: ctx.accounts.reward_vault.key(),
        reward_rate,
        acc_reward_per_share: 0,
        last_update_ts: now()?,
        total_weight: 0,
        total_staked: 0,
        rewards_funded: 0,
        rewards_emitted: 0,
        rewards_paid: 0,
        max_lock_secs,
        max_multiplier_bps,
        bump: ctx.bumps.stake_pool,
        reward_vault_bump: ctx.bumps.reward_vault,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct SetRewardRate<'info> {
    pub admin: Signer<'info>,
    #[account(has_one = admin)]
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project)]
    pub stake_pool: Box<Account<'info, StakePool>>,
}

pub fn set_reward_rate(ctx: Context<SetRewardRate>, reward_rate: u64) -> Result<()> {
    let pool = &mut ctx.accounts.stake_pool;
    update_pool(pool, now()?)?;
    pool.reward_rate = reward_rate;
    Ok(())
}

#[derive(Accounts)]
pub struct FundRewards<'info> {
    pub funder: Signer<'info>,
    #[account(has_one = mint, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project, has_one = reward_vault)]
    pub stake_pool: Box<Account<'info, StakePool>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub reward_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::authority = funder, token::token_program = token_program)]
    pub source: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn fund_rewards(ctx: Context<FundRewards>, amount: u64) -> Result<()> {
    let a = &mut *ctx.accounts;
    update_pool(&mut a.stake_pool, now()?)?;
    let received = deposit_measured(
        &a.token_program,
        &a.source,
        &mut a.reward_vault,
        &a.mint,
        &a.funder.to_account_info(),
        amount,
    )?;
    a.stake_pool.rewards_funded = a
        .stake_pool
        .rewards_funded
        .checked_add(received)
        .ok_or(VestingError::MathOverflow)?;
    emit!(RewardsFunded {
        project: a.project.key(),
        received,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub beneficiary: Signer<'info>,
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project, has_one = beneficiary)]
    pub schedule: Box<Account<'info, Schedule>>,
    #[account(mut, has_one = project)]
    pub stake_pool: Box<Account<'info, StakePool>>,
    #[account(
        init_if_needed,
        payer = beneficiary,
        space = DISCRIMINATOR_LEN + StakePosition::INIT_SPACE,
        seeds = [STAKE_SEED, schedule.key().as_ref()],
        bump,
    )]
    pub stake_position: Box<Account<'info, StakePosition>>,
    pub system_program: Program<'info, System>,
}

/// Stakes `amount` of the schedule's tokens still in the vault, locked for
/// `lock_secs` (longer lock, higher multiplier). Adding to a stake restarts
/// the lock, which may not end earlier than the current one.
pub fn stake(ctx: Context<Stake>, amount: u64, lock_secs: u64) -> Result<()> {
    let now = now()?;
    let a = &mut *ctx.accounts;
    require!(amount > 0, VestingError::ZeroAmount);
    require!(a.schedule.revoked_at == 0, VestingError::AlreadyRevoked);
    require!(!a.schedule.listed, VestingError::ScheduleListed);
    let free = a.schedule.remaining().saturating_sub(a.schedule.staked);
    require!(amount <= free, VestingError::InsufficientStakeable);

    let pos = &mut a.stake_position;
    if pos.schedule == Pubkey::default() {
        pos.schedule = a.schedule.key();
        pos.owner = a.beneficiary.key();
        pos.bump = ctx.bumps.stake_position;
    } else if pos.owner != a.beneficiary.key() {
        // Left over from a previous owner (OTC sale): only reusable empty.
        require!(
            pos.amount == 0 && pos.pending_rewards == 0,
            VestingError::ScheduleStaked
        );
        pos.owner = a.beneficiary.key();
    }
    let lock_secs_i = i64::try_from(lock_secs).map_err(|_| VestingError::InvalidTimestamp)?;
    let lock_end = now
        .checked_add(lock_secs_i)
        .ok_or(VestingError::InvalidTimestamp)?;
    require!(lock_end >= pos.lock_end_ts, VestingError::LockShortened);

    let pool = &mut a.stake_pool;
    update_pool(pool, now)?;
    settle(pool, pos)?;
    let multiplier = math::lock_multiplier(lock_secs, pool.max_lock_secs, pool.max_multiplier_bps);
    let new_amount = pos
        .amount
        .checked_add(amount)
        .ok_or(VestingError::MathOverflow)?;
    reweigh(pool, pos, new_amount, multiplier)?;
    pos.lock_end_ts = lock_end;
    a.schedule.staked = new_amount;
    emit!(Staked {
        schedule: a.schedule.key(),
        amount,
        total_staked: new_amount,
        multiplier_bps: multiplier,
        lock_end_ts: lock_end,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct Unstake<'info> {
    pub beneficiary: Signer<'info>,
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project, has_one = beneficiary)]
    pub schedule: Box<Account<'info, Schedule>>,
    #[account(mut, has_one = project)]
    pub stake_pool: Box<Account<'info, StakePool>>,
    #[account(
        mut,
        seeds = [STAKE_SEED, schedule.key().as_ref()],
        bump = stake_position.bump,
        constraint = stake_position.owner == beneficiary.key() @ VestingError::InsufficientStaked,
    )]
    pub stake_position: Box<Account<'info, StakePosition>>,
}

pub fn unstake(ctx: Context<Unstake>, amount: u64) -> Result<()> {
    let now = now()?;
    let a = &mut *ctx.accounts;
    let pos = &mut a.stake_position;
    require!(amount > 0, VestingError::ZeroAmount);
    require!(amount <= pos.amount, VestingError::InsufficientStaked);
    require!(now >= pos.lock_end_ts, VestingError::StakeLocked);
    let pool = &mut a.stake_pool;
    update_pool(pool, now)?;
    settle(pool, pos)?;
    let left = pos.amount - amount;
    let multiplier = pos.multiplier_bps;
    reweigh(pool, pos, left, multiplier)?;
    a.schedule.staked = left;
    emit!(Unstaked {
        schedule: a.schedule.key(),
        amount,
        total_staked: left,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct ClaimRewards<'info> {
    pub owner: Signer<'info>,
    #[account(has_one = mint, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project, has_one = reward_vault)]
    pub stake_pool: Box<Account<'info, StakePool>>,
    #[account(mut, has_one = owner)]
    pub stake_position: Box<Account<'info, StakePosition>>,
    #[account(
        constraint = schedule.key() == stake_position.schedule,
        has_one = project,
    )]
    pub schedule: Box<Account<'info, Schedule>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub reward_vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
    let a = &mut *ctx.accounts;
    update_pool(&mut a.stake_pool, now()?)?;
    settle(&a.stake_pool, &mut a.stake_position)?;
    let paid = pay_rewards(
        &a.project,
        &mut a.stake_pool,
        &mut a.stake_position,
        &a.reward_vault,
        &a.destination,
        &a.mint,
        &a.token_program,
    )?;
    require!(paid > 0, VestingError::NothingToClaim);
    emit!(RewardsClaimed {
        schedule: a.schedule.key(),
        owner: a.owner.key(),
        amount: paid,
    });
    Ok(())
}
