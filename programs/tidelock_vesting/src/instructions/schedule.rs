//! Creating, claiming, revoking and closing schedules.

use anchor_lang::prelude::*;
use anchor_lang::system_program;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::error::VestingError;
use crate::events::{Claimed, Revoked, ScheduleClosed, ScheduleCreated};
use crate::state::{Project, Schedule, ScheduleArgs, DISCRIMINATOR_LEN, SCHEDULE_SEED};
use crate::token::{deposit_measured, now, transfer_signed};

/// Most schedules one `create_schedules` call accepts (transaction size
/// limits the real number to about 6–8).
pub const MAX_BATCH: usize = 16;

fn record_created(project: &mut Project, schedule: Pubkey, s: &Schedule) -> Result<()> {
    project.obligated = project
        .obligated
        .checked_add(s.total)
        .ok_or(VestingError::MathOverflow)?;
    project.schedules_created = project
        .schedules_created
        .checked_add(1)
        .ok_or(VestingError::MathOverflow)?;
    emit!(ScheduleCreated {
        project: s.project,
        schedule,
        beneficiary: s.beneficiary,
        id: s.id,
        total: s.total,
        revocable: s.revocable,
    });
    Ok(())
}

fn take_unallocated(project: &mut Project, amount: u64) -> Result<()> {
    project.unallocated = project
        .unallocated
        .checked_sub(amount)
        .ok_or(VestingError::InsufficientUnallocated)?;
    Ok(())
}

#[derive(Accounts)]
#[instruction(args: ScheduleArgs)]
pub struct CreateSchedule<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin)]
    pub project: Box<Account<'info, Project>>,
    #[account(
        init,
        payer = payer,
        space = DISCRIMINATOR_LEN + Schedule::INIT_SPACE,
        seeds = [SCHEDULE_SEED, project.key().as_ref(), args.beneficiary.as_ref(), &args.id.to_le_bytes()],
        bump,
    )]
    pub schedule: Box<Account<'info, Schedule>>,
    pub system_program: Program<'info, System>,
}

/// Admin assigns unallocated vault tokens to a new schedule.
pub fn create_schedule(ctx: Context<CreateSchedule>, args: ScheduleArgs) -> Result<()> {
    args.validate()?;
    let a = &mut *ctx.accounts;
    take_unallocated(&mut a.project, args.total)?;
    let total = args.total;
    let s = args.into_schedule(a.project.key(), a.payer.key(), total, ctx.bumps.schedule);
    let key = a.schedule.key();
    record_created(&mut a.project, key, &s)?;
    a.schedule.set_inner(s);
    Ok(())
}

#[derive(Accounts)]
pub struct CreateSchedules<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    pub admin: Signer<'info>,
    #[account(mut, has_one = admin)]
    pub project: Box<Account<'info, Project>>,
    pub system_program: Program<'info, System>,
}

/// Batch version of `create_schedule`: the schedule PDAs are passed as
/// remaining accounts, in the same order as `args`.
pub fn create_schedules<'info>(
    ctx: Context<'info, CreateSchedules<'info>>,
    args: Vec<ScheduleArgs>,
) -> Result<()> {
    require!(
        !args.is_empty() && args.len() <= MAX_BATCH && args.len() == ctx.remaining_accounts.len(),
        VestingError::InvalidBatch
    );
    let project_key = ctx.accounts.project.key();
    let payer = ctx.accounts.payer.to_account_info();
    let system = ctx.accounts.system_program.to_account_info();
    for (args, account) in args.into_iter().zip(ctx.remaining_accounts.iter()) {
        args.validate()?;
        take_unallocated(&mut ctx.accounts.project, args.total)?;
        let id = args.id.to_le_bytes();
        let (pda, bump) = Pubkey::find_program_address(
            &[
                SCHEDULE_SEED,
                project_key.as_ref(),
                args.beneficiary.as_ref(),
                &id,
            ],
            &crate::ID,
        );
        require_keys_eq!(account.key(), pda, VestingError::InvalidScheduleAccount);
        let bump_bytes = [bump];
        let seeds: &[&[u8]] = &[
            SCHEDULE_SEED,
            project_key.as_ref(),
            args.beneficiary.as_ref(),
            &id,
            &bump_bytes,
        ];
        create_pda(
            &payer,
            account,
            &system,
            DISCRIMINATOR_LEN + Schedule::INIT_SPACE,
            seeds,
        )?;
        let total = args.total;
        let s = args.into_schedule(project_key, payer.key(), total, bump);
        {
            let mut data = account.try_borrow_mut_data()?;
            let mut out: &mut [u8] = &mut data;
            s.try_serialize(&mut out)?;
        }
        record_created(&mut ctx.accounts.project, pda, &s)?;
    }
    Ok(())
}

/// Creates a program-owned PDA account, also when someone pre-funded the
/// address with lamports to block a plain `create_account`.
fn create_pda<'info>(
    payer: &AccountInfo<'info>,
    account: &AccountInfo<'info>,
    system: &AccountInfo<'info>,
    space: usize,
    seeds: &[&[u8]],
) -> Result<()> {
    require!(
        account.owner == &system_program::ID && account.data_is_empty(),
        VestingError::ScheduleExists
    );
    let rent = Rent::get()?.minimum_balance(space);
    let current = account.lamports();
    if current == 0 {
        system_program::create_account(
            CpiContext::new_with_signer(
                system.key(),
                system_program::CreateAccount {
                    from: payer.clone(),
                    to: account.clone(),
                },
                &[seeds],
            ),
            rent,
            space as u64,
            &crate::ID,
        )
    } else {
        if current < rent {
            system_program::transfer(
                CpiContext::new(
                    system.key(),
                    system_program::Transfer {
                        from: payer.clone(),
                        to: account.clone(),
                    },
                ),
                rent - current,
            )?;
        }
        system_program::allocate(
            CpiContext::new_with_signer(
                system.key(),
                system_program::Allocate {
                    account_to_allocate: account.clone(),
                },
                &[seeds],
            ),
            space as u64,
        )?;
        system_program::assign(
            CpiContext::new_with_signer(
                system.key(),
                system_program::Assign {
                    account_to_assign: account.clone(),
                },
                &[seeds],
            ),
            &crate::ID,
        )
    }
}

#[derive(Accounts)]
#[instruction(args: ScheduleArgs)]
pub struct CreateFundedSchedule<'info> {
    #[account(mut)]
    pub payer: Signer<'info>,
    /// Owner of `source`; a wallet or a PDA of a calling program (e.g. the
    /// Tidelock airdrop).
    pub funder: Signer<'info>,
    #[account(mut, has_one = mint, has_one = vault, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::authority = funder, token::token_program = token_program)]
    pub source: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(
        init,
        payer = payer,
        space = DISCRIMINATOR_LEN + Schedule::INIT_SPACE,
        seeds = [SCHEDULE_SEED, project.key().as_ref(), args.beneficiary.as_ref(), &args.id.to_le_bytes()],
        bump,
    )]
    pub schedule: Box<Account<'info, Schedule>>,
    pub token_program: Interface<'info, TokenInterface>,
    pub system_program: Program<'info, System>,
}

/// Anyone pays `args.total` into the vault and creates a schedule backed by
/// exactly what arrived. Only the admin may make it revocable.
pub fn create_funded_schedule(
    ctx: Context<CreateFundedSchedule>,
    args: ScheduleArgs,
) -> Result<()> {
    args.validate()?;
    let a = &mut *ctx.accounts;
    require!(
        !args.revocable || a.funder.key() == a.project.admin,
        VestingError::RevocableNeedsAdmin
    );
    let received = deposit_measured(
        &a.token_program,
        &a.source,
        &mut a.vault,
        &a.mint,
        &a.funder.to_account_info(),
        args.total,
    )?;
    let s = args.into_schedule(a.project.key(), a.payer.key(), received, ctx.bumps.schedule);
    let key = a.schedule.key();
    record_created(&mut a.project, key, &s)?;
    a.schedule.set_inner(s);
    Ok(())
}

#[derive(Accounts)]
pub struct Claim<'info> {
    pub beneficiary: Signer<'info>,
    #[account(mut, has_one = mint, has_one = vault, has_one = token_program)]
    pub project: Box<Account<'info, Project>>,
    #[account(mut, has_one = project, has_one = beneficiary)]
    pub schedule: Box<Account<'info, Schedule>>,
    pub mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut)]
    pub vault: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = mint, token::token_program = token_program)]
    pub destination: Box<InterfaceAccount<'info, TokenAccount>>,
    pub token_program: Interface<'info, TokenInterface>,
}

/// Pays out everything vested and not yet released (minus staked tokens).
pub fn claim(ctx: Context<Claim>) -> Result<()> {
    let a = &mut *ctx.accounts;
    require!(!a.schedule.listed, VestingError::ScheduleListed);
    let amount = a.schedule.claimable(now()?);
    require!(amount > 0, VestingError::NothingToClaim);
    a.schedule.released = a
        .schedule
        .released
        .checked_add(amount)
        .ok_or(VestingError::MathOverflow)?;
    a.project.obligated = a
        .project
        .obligated
        .checked_sub(amount)
        .ok_or(VestingError::MathOverflow)?;
    a.project.total_released = a
        .project
        .total_released
        .checked_add(amount)
        .ok_or(VestingError::MathOverflow)?;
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
    emit!(Claimed {
        schedule: a.schedule.key(),
        beneficiary: a.beneficiary.key(),
        amount,
        released: a.schedule.released,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct CloseSchedule<'info> {
    #[account(
        mut,
        close = rent_payer,
        constraint = schedule.remaining() == 0 && schedule.staked == 0 && !schedule.listed
            @ VestingError::ScheduleNotFinished,
    )]
    pub schedule: Box<Account<'info, Schedule>>,
    /// CHECK: receives the rent; must be the original payer.
    #[account(mut, address = schedule.rent_payer)]
    pub rent_payer: UncheckedAccount<'info>,
}

/// Closes a fully paid-out (or clawed-back) schedule; anyone may call it.
pub fn close_schedule(ctx: Context<CloseSchedule>) -> Result<()> {
    emit!(ScheduleClosed {
        schedule: ctx.accounts.schedule.key(),
    });
    Ok(())
}

/// Revokes `schedule` at `now`: freezes vesting and returns the unvested part.
/// Returns the clawed-back amount. A listing does not block a clawback;
/// `buy` refuses revoked schedules.
pub(crate) fn apply_revoke(
    project: &mut Project,
    schedule: &mut Schedule,
    now: i64,
) -> Result<u64> {
    require!(schedule.revocable, VestingError::NotRevocable);
    require!(schedule.revoked_at == 0, VestingError::AlreadyRevoked);
    let vested = schedule.vested_at(now);
    let clawed = schedule.total.saturating_sub(vested);
    schedule.revoked_at = now.max(1);
    schedule.clawed_back = clawed;
    project.obligated = project
        .obligated
        .checked_sub(clawed)
        .ok_or(VestingError::MathOverflow)?;
    project.total_clawed_back = project
        .total_clawed_back
        .checked_add(clawed)
        .ok_or(VestingError::MathOverflow)?;
    Ok(clawed)
}

pub(crate) fn emit_revoked(schedule: Pubkey, s: &Schedule, rewards_paid: u64) {
    emit!(Revoked {
        schedule,
        clawed_back: s.clawed_back,
        vested: s.total.saturating_sub(s.clawed_back),
        rewards_paid,
    });
}
