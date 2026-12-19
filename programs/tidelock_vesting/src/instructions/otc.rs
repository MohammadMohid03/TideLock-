//! OTC transfers: a beneficiary lists a schedule's remaining allocation for
//! a price in any quote token; a buyer pays and becomes the beneficiary in
//! one atomic instruction. The schedule itself (cliff, end, revocability,
//! clawback rules) moves unchanged.

use anchor_lang::prelude::*;
use anchor_spl::token_interface::{Mint, TokenAccount, TokenInterface};

use crate::error::VestingError;
use crate::events::{Listed, ListingCancelled, Sold};
use crate::state::{Listing, Schedule, StakePosition, DISCRIMINATOR_LEN, LISTING_SEED, STAKE_SEED};
use crate::token::{now, transfer_in};

#[derive(Accounts)]
pub struct List<'info> {
    #[account(mut)]
    pub beneficiary: Signer<'info>,
    #[account(mut, has_one = beneficiary)]
    pub schedule: Box<Account<'info, Schedule>>,
    #[account(
        init,
        payer = beneficiary,
        space = DISCRIMINATOR_LEN + Listing::INIT_SPACE,
        seeds = [LISTING_SEED, schedule.key().as_ref()],
        bump,
    )]
    pub listing: Box<Account<'info, Listing>>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    pub system_program: Program<'info, System>,
}

pub fn list(ctx: Context<List>, price: u64, expiry_ts: i64) -> Result<()> {
    let now = now()?;
    let a = &mut *ctx.accounts;
    require!(price > 0, VestingError::ZeroPrice);
    require!(expiry_ts > now, VestingError::ListingExpired);
    require!(a.schedule.revoked_at == 0, VestingError::AlreadyRevoked);
    require!(a.schedule.staked == 0, VestingError::ScheduleStaked);
    require!(a.schedule.remaining() > 0, VestingError::NothingToSell);
    a.schedule.listed = true;
    a.listing.set_inner(Listing {
        schedule: a.schedule.key(),
        seller: a.beneficiary.key(),
        quote_mint: a.quote_mint.key(),
        price,
        expiry_ts,
        bump: ctx.bumps.listing,
    });
    emit!(Listed {
        schedule: a.schedule.key(),
        seller: a.beneficiary.key(),
        quote_mint: a.quote_mint.key(),
        price,
        expiry_ts,
    });
    Ok(())
}

#[derive(Accounts)]
pub struct CancelListing<'info> {
    #[account(mut)]
    pub seller: Signer<'info>,
    #[account(mut, constraint = schedule.key() == listing.schedule)]
    pub schedule: Box<Account<'info, Schedule>>,
    #[account(mut, has_one = seller, close = seller)]
    pub listing: Box<Account<'info, Listing>>,
}

pub fn cancel_listing(ctx: Context<CancelListing>) -> Result<()> {
    ctx.accounts.schedule.listed = false;
    emit!(ListingCancelled {
        schedule: ctx.accounts.schedule.key(),
    });
    Ok(())
}

#[derive(Accounts)]
pub struct Buy<'info> {
    pub buyer: Signer<'info>,
    #[account(mut, constraint = schedule.key() == listing.schedule)]
    pub schedule: Box<Account<'info, Schedule>>,
    #[account(mut, has_one = seller, has_one = quote_mint, close = seller)]
    pub listing: Box<Account<'info, Listing>>,
    /// CHECK: receives the listing rent; checked by `has_one`.
    #[account(mut)]
    pub seller: UncheckedAccount<'info>,
    pub quote_mint: Box<InterfaceAccount<'info, Mint>>,
    #[account(mut, token::mint = quote_mint, token::authority = buyer, token::token_program = quote_token_program)]
    pub buyer_quote: Box<InterfaceAccount<'info, TokenAccount>>,
    #[account(mut, token::mint = quote_mint, token::authority = seller, token::token_program = quote_token_program)]
    pub seller_quote: Box<InterfaceAccount<'info, TokenAccount>>,
    /// CHECK: the schedule's stake-position PDA; may not exist. If it does,
    /// it must hold no unpaid rewards (they belong to the seller).
    #[account(seeds = [STAKE_SEED, schedule.key().as_ref()], bump)]
    pub stake_position: UncheckedAccount<'info>,
    pub quote_token_program: Interface<'info, TokenInterface>,
}

/// Pays the seller and makes the buyer the beneficiary. `expected_price`
/// guards against the listing being replaced at a higher price.
pub fn buy(ctx: Context<Buy>, expected_price: u64) -> Result<()> {
    let now = now()?;
    let a = &mut *ctx.accounts;
    let listing = &a.listing;
    require!(now < listing.expiry_ts, VestingError::ListingExpired);
    require!(listing.price == expected_price, VestingError::PriceMismatch);
    require_keys_neq!(a.buyer.key(), listing.seller, VestingError::SelfPurchase);
    require_keys_eq!(
        a.schedule.beneficiary,
        listing.seller,
        VestingError::NothingToSell
    );
    require!(a.schedule.revoked_at == 0, VestingError::AlreadyRevoked);
    require!(a.schedule.staked == 0, VestingError::ScheduleStaked);
    let remaining = a.schedule.remaining();
    require!(remaining > 0, VestingError::NothingToSell);

    let pos_info = a.stake_position.to_account_info();
    if pos_info.owner == &crate::ID && !pos_info.data_is_empty() {
        let data = pos_info.try_borrow_data()?;
        let pos = StakePosition::try_deserialize(&mut &data[..])?;
        require!(
            pos.amount == 0 && pos.pending_rewards == 0,
            VestingError::ScheduleStaked
        );
    }

    transfer_in(
        &a.quote_token_program,
        &a.buyer_quote,
        &a.seller_quote,
        &a.quote_mint,
        &a.buyer.to_account_info(),
        listing.price,
    )?;
    let price = listing.price;
    a.schedule.beneficiary = a.buyer.key();
    a.schedule.listed = false;
    emit!(Sold {
        schedule: a.schedule.key(),
        seller: a.seller.key(),
        buyer: a.buyer.key(),
        price,
        remaining,
    });
    Ok(())
}
