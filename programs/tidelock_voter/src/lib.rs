//! # Tidelock voter
//!
//! SPL Governance (Realms) voter-weight plugin: voting power comes from
//! locked and staked tokens in `tidelock_vesting`.
//!
//! Instructions arrive in Phase 4; see `PLAN.md`.

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;

declare_id!("77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi");

#[program]
pub mod tidelock_voter {}
