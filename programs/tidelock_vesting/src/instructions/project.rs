//! Project setup, funding and admin.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::error::VestingError;
use crate::events::{AdminChanged, ProjectCreated, UnallocatedWithdrawn, VaultFunded};
use crate::state::{Project, DISCRIMINATOR_LEN, PROJECT_SEED, VAULT_SEED};
use crate::token::{check_mint, deposit_measured, transfer_signed};

#[derive(Accounts)]
pub struct CreateProject<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub admin: Signer<'info>,

    #[account(
        init,
        payer = payer,
        space = DISCRIMINATOR_LEN + Project::INIT_SPACE,
        seeds = [PROJECT_SEED, mint.key().as_ref(), admin.key().as_ref()],
        bump,
    )]
    pub project: Box<Account<'info, Project>>,

    #[account(mint::token_program = token_program)]
    pub mint: Box<InterfaceAccount<'info, Mint>>,

    #[account(
        init,
        payer = payer,
        seeds = [VAULT_SEED, project.key().as_ref()],
        bump,
        token::mint = mint,
        token::authority = project,
        token::token_program = token_program,
    )]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,

    /// Receives clawed-back tokens.
    #[account(token::mint = mint, token::token_program = token_program)]
    pub treasury: Box<InterfaceAccount<'info, TokenAccount>>,

    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

pub fn create_project(ctx: Context<CreateProject>) -> Result<()> {
    let info = check_mint(&ctx.accounts.mint)?;
    let project = &mut ctx.accounts.project;
    project.set_inner(Project {
        admin: ctx.accounts.admin.key(),
        pending_admin: Pubkey::default(),
        creator: ctx.accounts.admin.key(),
        mint: ctx.accounts.mint.key(),
        token_program: ctx.accounts.token_program.key(),
        vault: ctx.accounts.vault.key(),
        treasury: ctx.accounts.treasury.key(),
        unallocated: 0,
        obligated: 0,
        schedules_created: 0,
        total_released: 0,
        total_clawed_back: 0,
        freeze_authority_set: info.freeze_authority_set,
        has_transfer_fee: info.has_transfer_fee,
        bump: ctx.bumps.project,
        vault_bump: ctx.bumps.vault,
    });
    emit!(ProjectCreated {
        project: project.key(),
        admin: project.admin,
        mint: project.mint,
        freeze_authority_set: info.freeze_authority_set,
        has_transfer_fee: info.has_transfer_fee,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct FundVault<'info> {
    pub funder: Signer<'info>,
    #[account(mut, has_one = mint, has_one = vault, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::authority = funder, token::token_program = token_program)]
    pub source: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

/// Anyone may add tokens; they become unallocated (assignable by the admin).
pub fn fund_vault(ctx: Context<FundVault>, amount: u64) -> Result<()> {
    let a = &mut *ctx.accounts;
    let received = deposit_measured(
        &a.token_program,
        &a.source,
        &mut a.vault,
        &a.mint,
        &a.funder.to_account_info(),
        amount,
    )?;
    a.project.unallocated = a
        .project
        .unallocated
        .checked_add(received)
        .ok_or(VestingError::MathOverflow)?;
    emit!(VaultFunded {
        project: a.project.key(),
        funder: a.funder.key(),
        amount,
        received,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct WithdrawUnallocated<'info> {
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin, has_one = mint, has_one = vault, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

/// Returns unassigned tokens; assigned (obligated) tokens can never leave
/// this way.
pub fn withdraw_unallocated(ctx: Context<WithdrawUnallocated>, amount: u64) -> Result<()> {
    let a = &mut *ctx.accounts;
    require!(amount > 0, VestingError::ZeroAmount);
    a.project.unallocated = a
        .project
        .unallocated
        .checked_sub(amount)
        .ok_or(VestingError::InsufficientUnallocated)?;
    let project = &a.project;
    transfer_signed(
        &a.token_program,
        &a.vault,
        &a.destination,
        &a.mint,
        &project.to_account_info(),
        &project.signer_seeds(),
        amount,
    )?;
    emit!(UnallocatedWithdrawn {
        project: project.key(),
        amount,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct SetTreasury<'info> {
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin, has_one = mint, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(token::mint = mint, token::token_program = token_program)]
    pub treasury: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

pub fn set_treasury(ctx: Context<SetTreasury>) -> Result<()> {
    ctx.accounts.project.treasury = ctx.accounts.treasury.key();
    Ok(())
}

#[derive(Accounts)]
pub struct UpdateAdmin<'info> {
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin)]
    pub project: Box<Account<'info, Project>>,
}

/// Step 1 of 2: propose a new admin (e.g. a Squads vault).
/// `Pubkey::default()` cancels a proposal.
pub fn update_admin(ctx: Context<UpdateAdmin>, new_admin: Pubkey) -> Result<()> {
    ctx.accounts.project.pending_admin = new_admin;
    Ok(())
}

#[derive(Accounts)]
pub struct AcceptAdmin<'info> {
    pub new_admin: Signer<'info>,
    #[account(mut)]
    pub project: Box<Account<'info, Project>>,
}

/// Step 2 of 2: the proposed admin signs to take over, so a typo can never
/// lock the project.
pub fn accept_admin(ctx: Context<AcceptAdmin>) -> Result<()> {
    let project = &mut ctx.accounts.project;
    require_keys_neq!(
        project.pending_admin,
        Pubkey::default(),
        VestingError::NotPendingAdmin
    );
    require_keys_eq!(
        project.pending_admin,
        ctx.accounts.new_admin.key(),
        VestingError::NotPendingAdmin
    );
    let old = project.admin;
    project.admin = project.pending_admin;
    project.pending_admin = Pubkey::default();
    emit!(AdminChanged {
        project: project.key(),
        old_admin: old,
        new_admin: project.admin,
    });
    Ok(())
}
