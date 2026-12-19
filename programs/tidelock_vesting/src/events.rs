//! Events for indexers and the dashboard (`emit!` logs).

use anchor_lang::prelude::*;

#[event]
pub struct ProjectCreated {
    pub project: Pubkey,
    pub admin: Pubkey,
    pub mint: Pubkey,
    pub freeze_authority_set: bool,
    pub has_transfer_fee: bool,
}

#[event]
pub struct VaultFunded {
    pub project: Pubkey,
    pub funder: Pubkey,
    pub amount: u64,
    pub received: u64,
}

#[event]
pub struct UnallocatedWithdrawn {
    pub project: Pubkey,
    pub amount: u64,
}

#[event]
pub struct ScheduleCreated {
    pub project: Pubkey,
    pub schedule: Pubkey,
    pub beneficiary: Pubkey,
    pub id: u64,
    pub total: u64,
    pub revocable: bool,
}

#[event]
pub struct Claimed {
    pub schedule: Pubkey,
    pub beneficiary: Pubkey,
    pub amount: u64,
    pub released: u64,
}

#[event]
pub struct Revoked {
    pub schedule: Pubkey,
    pub clawed_back: u64,
    pub vested: u64,
    pub rewards_paid: u64,
}

#[event]
pub struct AdminChanged {
    pub project: Pubkey,
    pub old_admin: Pubkey,
    pub new_admin: Pubkey,
}

#[event]
pub struct ScheduleClosed {
    pub schedule: Pubkey,
}

#[event]
pub struct Staked {
    pub schedule: Pubkey,
    pub amount: u64,
    pub total_staked: u64,
    pub multiplier_bps: u16,
    pub lock_end_ts: i64,
}

#[event]
pub struct Unstaked {
    pub schedule: Pubkey,
    pub amount: u64,
    pub total_staked: u64,
}

#[event]
pub struct RewardsClaimed {
    pub schedule: Pubkey,
    pub owner: Pubkey,
    pub amount: u64,
}

#[event]
pub struct RewardsFunded {
    pub project: Pubkey,
    pub received: u64,
}

#[event]
pub struct Listed {
    pub schedule: Pubkey,
    pub seller: Pubkey,
    pub quote_mint: Pubkey,
    pub price: u64,
    pub expiry_ts: i64,
}

#[event]
pub struct ListingCancelled {
    pub schedule: Pubkey,
}

#[event]
pub struct Sold {
    pub schedule: Pubkey,
    pub seller: Pubkey,
    pub buyer: Pubkey,
    pub price: u64,
    pub remaining: u64,
}
