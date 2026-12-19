//! # Tidelock vesting
//!
//! Core program: projects, the token vault, vesting schedules, staking of
//! locked tokens, clawback and OTC transfers of schedules.
//!
//! Instructions arrive in Phase 1 (vesting) and Phase 2 (staking); see
//! `PLAN.md`.

#![allow(unexpected_cfgs)]

use anchor_lang::prelude::*;

declare_id!("9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL");

#[program]
pub mod tidelock_vesting {}
