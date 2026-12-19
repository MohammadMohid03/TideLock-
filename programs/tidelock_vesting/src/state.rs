//! Account layouts.

use anchor_lang::prelude::*;

use crate::error::VestingError;
use crate::math::{self, Milestone, ScheduleKind, MAX_MILESTONES};

pub const PROJECT_SEED: &[u8] = b"project";
pub const VAULT_SEED: &[u8] = b"vault";
pub const SCHEDULE_SEED: &[u8] = b"schedule";
pub const STAKE_POOL_SEED: &[u8] = b"stake_pool";
pub const REWARD_VAULT_SEED: &[u8] = b"reward_vault";
pub const STAKE_SEED: &[u8] = b"stake";
pub const LISTING_SEED: &[u8] = b"listing";

pub const DISCRIMINATOR_LEN: usize = 8;

/// A token project: one mint, one vault, one admin.
///
/// Vault accounting: `vault balance ≥ unallocated + obligated` at all times.
/// `obligated` is what live schedules still owe (`total − released −
/// clawed_back` summed); `unallocated` is funded but not yet assigned.
#[account]
#[derive(InitSpace, Debug)]
pub struct Project {
    /// Admin (intended to be a multisig).
    pub admin: Pubkey,
    /// Proposed admin; `Pubkey::default()` when none.
    pub pending_admin: Pubkey,
    /// Admin at creation; part of the PDA seeds, never changes.
    pub creator: Pubkey,
    pub mint: Pubkey,
    pub token_program: Pubkey,
    pub vault: Pubkey,
    /// Token account that receives clawed-back tokens.
    pub treasury: Pubkey,
    pub unallocated: u64,
    pub obligated: u64,
    pub schedules_created: u64,
    pub total_released: u64,
    pub total_clawed_back: u64,
    /// The mint has a freeze authority (clients should warn).
    pub freeze_authority_set: bool,
    /// The mint charges a Token-2022 transfer fee.
    pub has_transfer_fee: bool,
    pub bump: u8,
    pub vault_bump: u8,
}

impl Project {
    pub fn signer_seeds(&self) -> [&[u8]; 4] {
        [
            PROJECT_SEED,
            self.mint.as_ref(),
            self.creator.as_ref(),
            std::slice::from_ref(&self.bump),
        ]
    }
}

/// One beneficiary's vesting schedule.
///
/// PDA seeds use `seed_key` (the first beneficiary) so the address stays
/// fixed when the schedule is sold OTC and `beneficiary` changes.
#[account]
#[derive(InitSpace, Debug)]
pub struct Schedule {
    pub project: Pubkey,
    pub beneficiary: Pubkey,
    pub seed_key: Pubkey,
    pub id: u64,
    /// Receives the rent when the schedule is closed.
    pub rent_payer: Pubkey,
    pub total: u64,
    pub released: u64,
    pub clawed_back: u64,
    /// Locked tokens currently staked (Phase 2).
    pub staked: u64,
    pub kind: ScheduleKind,
    pub start_ts: i64,
    pub cliff_ts: i64,
    pub end_ts: i64,
    pub period_secs: u64,
    #[max_len(MAX_MILESTONES)]
    pub milestones: Vec<Milestone>,
    pub revocable: bool,
    /// 0 while live; the revoke time once clawed back.
    pub revoked_at: i64,
    /// An OTC listing is open (Phase 3).
    pub listed: bool,
    pub bump: u8,
}

impl Schedule {
    /// Vested amount at `now`. Vesting stops at the revoke time.
    pub fn vested_at(&self, now: i64) -> u64 {
        let t = if self.revoked_at != 0 {
            now.min(self.revoked_at)
        } else {
            now
        };
        let curve = match self.kind {
            ScheduleKind::Linear => math::linear_vested(
                self.total,
                self.start_ts,
                self.cliff_ts,
                self.end_ts,
                self.period_secs,
                t,
            ),
            ScheduleKind::Milestones => math::milestones_vested(self.total, &self.milestones, t),
        };
        curve.min(self.total.saturating_sub(self.clawed_back))
    }

    /// Tokens the vault still holds for this schedule.
    pub fn remaining(&self) -> u64 {
        self.total
            .saturating_sub(self.released)
            .saturating_sub(self.clawed_back)
    }

    /// Vested, unreleased and not staked: what `claim` pays out now.
    pub fn claimable(&self, now: i64) -> u64 {
        let vested_unreleased = self.vested_at(now).saturating_sub(self.released);
        let free = self.remaining().saturating_sub(self.staked);
        vested_unreleased.min(free)
    }

    /// Locked (not yet vested) tokens.
    pub fn locked(&self, now: i64) -> u64 {
        self.total
            .saturating_sub(self.clawed_back)
            .saturating_sub(self.vested_at(now))
    }
}

/// Parameters of a new schedule.
#[derive(AnchorSerialize, AnchorDeserialize, Clone, Debug, PartialEq, Eq)]
pub struct ScheduleArgs {
    pub beneficiary: Pubkey,
    pub id: u64,
    pub total: u64,
    pub kind: ScheduleKind,
    pub start_ts: i64,
    pub cliff_ts: i64,
    pub end_ts: i64,
    pub period_secs: u64,
    pub milestones: Vec<Milestone>,
    pub revocable: bool,
}

impl ScheduleArgs {
    pub fn validate(&self) -> Result<()> {
        require!(self.total > 0, VestingError::ZeroAmount);
        require_keys_neq!(
            self.beneficiary,
            Pubkey::default(),
            VestingError::InvalidBatch
        );
        match self.kind {
            ScheduleKind::Linear => {
                require!(
                    self.start_ts <= self.cliff_ts
                        && self.cliff_ts <= self.end_ts
                        && self.start_ts < self.end_ts,
                    VestingError::InvalidTimes
                );
                require!(
                    math::validate_linear(
                        self.start_ts,
                        self.cliff_ts,
                        self.end_ts,
                        self.period_secs
                    ),
                    VestingError::InvalidPeriod
                );
                require!(self.milestones.is_empty(), VestingError::InvalidMilestones);
            }
            ScheduleKind::Milestones => {
                require!(
                    math::validate_milestones(&self.milestones),
                    VestingError::InvalidMilestones
                );
            }
        }
        Ok(())
    }

    /// Builds the account; `total` may differ from `self.total` when a
    /// transfer fee was taken on the way in.
    pub fn into_schedule(
        self,
        project: Pubkey,
        rent_payer: Pubkey,
        total: u64,
        bump: u8,
    ) -> Schedule {
        let (start, cliff, end) = match self.kind {
            ScheduleKind::Linear => (self.start_ts, self.cliff_ts, self.end_ts),
            ScheduleKind::Milestones => {
                let first = self.milestones.first().map_or(0, |m| m.ts);
                let last = self.milestones.last().map_or(0, |m| m.ts);
                (first, first, last)
            }
        };
        Schedule {
            project,
            beneficiary: self.beneficiary,
            seed_key: self.beneficiary,
            id: self.id,
            rent_payer,
            total,
            released: 0,
            clawed_back: 0,
            staked: 0,
            kind: self.kind,
            start_ts: start,
            cliff_ts: cliff,
            end_ts: end,
            period_secs: self.period_secs,
            milestones: self.milestones,
            revocable: self.revocable,
            revoked_at: 0,
            listed: false,
            bump,
        }
    }
}

/// Staking settings and the reward accumulator of a project.
#[account]
#[derive(InitSpace, Debug)]
pub struct StakePool {
    pub project: Pubkey,
    pub reward_vault: Pubkey,
    /// Reward tokens emitted per second while anything is staked.
    pub reward_rate: u64,
    /// Rewards per unit of weight, scaled by `REWARD_PRECISION`.
    pub acc_reward_per_share: u128,
    pub last_update_ts: i64,
    /// Sum of all positions' weights.
    pub total_weight: u128,
    pub total_staked: u64,
    /// Rewards deposited into the reward vault (net of transfer fees).
    pub rewards_funded: u64,
    /// Rewards assigned to stakers so far (`≤ rewards_funded`).
    pub rewards_emitted: u64,
    /// Rewards transferred out so far (`≤ rewards_emitted`).
    pub rewards_paid: u64,
    pub max_lock_secs: u64,
    pub max_multiplier_bps: u16,
    pub bump: u8,
    pub reward_vault_bump: u8,
}

/// A schedule's stake.
#[account]
#[derive(InitSpace, Debug)]
pub struct StakePosition {
    pub schedule: Pubkey,
    pub owner: Pubkey,
    pub amount: u64,
    pub multiplier_bps: u16,
    pub weight: u128,
    pub reward_debt: u128,
    /// Settled, unpaid rewards.
    pub pending_rewards: u64,
    pub lock_end_ts: i64,
    pub bump: u8,
}

/// An OTC offer to sell a schedule's remaining tokens.
#[account]
#[derive(InitSpace, Debug)]
pub struct Listing {
    pub schedule: Pubkey,
    pub seller: Pubkey,
    pub quote_mint: Pubkey,
    pub price: u64,
    pub expiry_ts: i64,
    pub bump: u8,
}
