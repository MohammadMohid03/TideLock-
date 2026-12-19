//! # Tidelock airdrop
//!
//! Merkle distributor. A claim either pays out at once or calls
//! `tidelock_vesting` (CPI) to create a vesting schedule for the claimer.
//!
//! Instructions arrive in Phase 3; see `PLAN.md`.

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;

declare_id!("CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw");

#[program]
pub mod tidelock_airdrop {}
