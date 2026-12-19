use anchor_lang::prelude::*;

#[error_code]
pub enum VestingError {
    #[msg("Mint uses a Token-2022 extension Tidelock does not support")]
    UnsupportedMintExtension,
    #[msg("Amount must be greater than zero")]
    ZeroAmount,
    #[msg("Arithmetic overflow")]
    MathOverflow,
    #[msg("Not enough unallocated tokens in the vault")]
    InsufficientUnallocated,
    #[msg("Vesting timestamps are invalid")]
    InvalidTimes,
    #[msg("Vesting period is invalid")]
    InvalidPeriod,
    #[msg("Milestones are invalid")]
    InvalidMilestones,
    #[msg("Nothing to claim")]
    NothingToClaim,
    #[msg("Schedule is not revocable")]
    NotRevocable,
    #[msg("Schedule was already revoked")]
    AlreadyRevoked,
    #[msg("Signer is not the pending admin")]
    NotPendingAdmin,
    #[msg("Schedule still holds tokens, a stake or a listing")]
    ScheduleNotFinished,
    #[msg("Batch is empty, too large, or does not match the accounts passed")]
    InvalidBatch,
    #[msg("Schedule account does not match its seeds")]
    InvalidScheduleAccount,
    #[msg("Schedule account already exists")]
    ScheduleExists,
    #[msg("Only the project admin may create revocable schedules")]
    RevocableNeedsAdmin,
    #[msg("Invalid timestamp")]
    InvalidTimestamp,
    #[msg("Stake pool settings are invalid")]
    InvalidStakeSettings,
    #[msg("Amount exceeds the unstaked locked balance")]
    InsufficientStakeable,
    #[msg("Amount exceeds the staked balance")]
    InsufficientStaked,
    #[msg("Stake is still locked")]
    StakeLocked,
    #[msg("New lock ends before the current lock")]
    LockShortened,
    #[msg("Stake position accounts are required for a staked schedule")]
    StakeAccountsRequired,
    #[msg("Reward vault cannot cover the pending rewards")]
    RewardVaultShort,
    #[msg("Schedule is staked")]
    ScheduleStaked,
    #[msg("Schedule is listed for sale")]
    ScheduleListed,
    #[msg("Listing has expired")]
    ListingExpired,
    #[msg("Price must be greater than zero")]
    ZeroPrice,
    #[msg("Buyer cannot be the seller")]
    SelfPurchase,
    #[msg("Schedule has nothing left to transfer")]
    NothingToSell,
    #[msg("Price changed since the buyer signed")]
    PriceMismatch,
}
