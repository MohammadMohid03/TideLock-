//! Token CPI helpers and the Token-2022 mint policy.

use anchor_lang::prelude::*;
use anchor_spl::token_2022::spl_token_2022::extension::{
    BaseStateWithExtensions, ExtensionType, StateWithExtensions,
};
use anchor_spl::token_2022::spl_token_2022::state::Mint as MintState;
use anchor_spl::token_interface::{self, Mint, TokenAccount, TokenInterface, TransferChecked};

use crate::error::VestingError;

/// Mint extensions Tidelock accepts. Anything else is refused, so new
/// extensions are rejected by default. Notably refused:
/// - `PermanentDelegate`: the delegate could drain the vault.
/// - `TransferHook`: arbitrary CPI on every transfer (re-entrancy, and the
///   hook could block payouts).
/// - `NonTransferable`, `DefaultAccountState` (vault may start frozen),
///   confidential transfers (balances invisible to the program), `Pausable`.
///
/// `TransferFeeConfig` is accepted: deposits are credited by the vault's
/// measured balance change, so fees never create unbacked obligations.
const ALLOWED_MINT_EXTENSIONS: &[ExtensionType] = &[
    ExtensionType::TransferFeeConfig,
    ExtensionType::MintCloseAuthority,
    ExtensionType::InterestBearingConfig,
    ExtensionType::MetadataPointer,
    ExtensionType::TokenMetadata,
    ExtensionType::GroupPointer,
    ExtensionType::TokenGroup,
    ExtensionType::GroupMemberPointer,
    ExtensionType::TokenGroupMember,
];

/// What a mint check found.
pub struct MintInfo {
    pub freeze_authority_set: bool,
    pub has_transfer_fee: bool,
}

/// Rejects mints using extensions outside the allowlist.
pub fn check_mint(mint: &InterfaceAccount<'_, Mint>) -> Result<MintInfo> {
    let freeze_authority_set = mint.freeze_authority.is_some();
    let info = mint.to_account_info();
    if *info.owner != anchor_spl::token_2022::ID {
        return Ok(MintInfo {
            freeze_authority_set,
            has_transfer_fee: false,
        });
    }
    let data = info.try_borrow_data()?;
    let state = StateWithExtensions::<MintState>::unpack(&data)?;
    let mut has_transfer_fee = false;
    for ext in state.get_extension_types()? {
        require!(
            ALLOWED_MINT_EXTENSIONS.contains(&ext),
            VestingError::UnsupportedMintExtension
        );
        has_transfer_fee |= ext == ExtensionType::TransferFeeConfig;
    }
    Ok(MintInfo {
        freeze_authority_set,
        has_transfer_fee,
    })
}

/// Transfers `amount` signed by `authority` (a wallet).
pub fn transfer_in<'info>(
    token_program: &Interface<'info, TokenInterface>,
    from: &InterfaceAccount<'info, TokenAccount>,
    to: &InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    authority: &AccountInfo<'info>,
    amount: u64,
) -> Result<()> {
    let accounts = TransferChecked {
        from: from.to_account_info(),
        mint: mint.to_account_info(),
        to: to.to_account_info(),
        authority: authority.clone(),
    };
    token_interface::transfer_checked(
        CpiContext::new(token_program.key(), accounts),
        amount,
        mint.decimals,
    )
}

/// Transfers `amount` signed by a PDA.
pub fn transfer_signed<'info>(
    token_program: &Interface<'info, TokenInterface>,
    from: &InterfaceAccount<'info, TokenAccount>,
    to: &InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    authority: &AccountInfo<'info>,
    seeds: &[&[u8]],
    amount: u64,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }
    let accounts = TransferChecked {
        from: from.to_account_info(),
        mint: mint.to_account_info(),
        to: to.to_account_info(),
        authority: authority.clone(),
    };
    token_interface::transfer_checked(
        CpiContext::new_with_signer(token_program.key(), accounts, &[seeds]),
        amount,
        mint.decimals,
    )
}

/// Deposits `amount` and returns what the destination actually received
/// (less than `amount` when the mint charges a transfer fee).
pub fn deposit_measured<'info>(
    token_program: &Interface<'info, TokenInterface>,
    from: &InterfaceAccount<'info, TokenAccount>,
    to: &mut InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    authority: &AccountInfo<'info>,
    amount: u64,
) -> Result<u64> {
    require!(amount > 0, VestingError::ZeroAmount);
    let before = to.amount;
    transfer_in(token_program, from, to, mint, authority, amount)?;
    to.reload()?;
    let received = to
        .amount
        .checked_sub(before)
        .ok_or(VestingError::MathOverflow)?;
    require!(received > 0, VestingError::ZeroAmount);
    Ok(received)
}

/// Deposits `amount` signed by a PDA and returns what arrived.
#[allow(clippy::too_many_arguments)]
pub fn deposit_measured_signed<'info>(
    token_program: &Interface<'info, TokenInterface>,
    from: &InterfaceAccount<'info, TokenAccount>,
    to: &mut InterfaceAccount<'info, TokenAccount>,
    mint: &InterfaceAccount<'info, Mint>,
    authority: &AccountInfo<'info>,
    seeds: &[&[u8]],
    amount: u64,
) -> Result<u64> {
    require!(amount > 0, VestingError::ZeroAmount);
    let before = to.amount;
    transfer_signed(token_program, from, to, mint, authority, seeds, amount)?;
    to.reload()?;
    let received = to
        .amount
        .checked_sub(before)
        .ok_or(VestingError::MathOverflow)?;
    require!(received > 0, VestingError::ZeroAmount);
    Ok(received)
}

/// Current unix time.
pub fn now() -> Result<i64> {
    Ok(Clock::get()?.unix_timestamp)
}
