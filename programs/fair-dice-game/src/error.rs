use anchor_lang::prelude::*;

#[error_code]
pub enum FairDiceError {
    #[msg("Invalid target number. Must be between 1 and 99")]
    InvalidTarget,
    
    #[msg("Invalid bet amount. Must be greater than 0")]
    InvalidBetAmount,
    
    #[msg("Insufficient funds in house vault")]
    InsufficientHouseFunds,
    
    #[msg("Bet is not in pending state")]
    BetNotPending,
    
    #[msg("Bet already fulfilled")]
    BetAlreadyFulfilled,
    
    #[msg("VRF request not fulfilled yet")]
    VrfNotFulfilled,
    
    #[msg("Invalid house edge. Must be between 0 and 100 (percentage)")]
    InvalidHouseEdge,
    
    #[msg("Unauthorized: Only house authority can perform this action")]
    Unauthorized,
    
    #[msg("Bet timeout: VRF request expired")]
    BetTimeout,
    
    #[msg("Invalid payout calculation")]
    InvalidPayout,
    
    #[msg("Invalid VRF result")]
    InvalidVrfResult,
    
    #[msg("Math overflow in calculation")]
    MathOverflow,
    
    #[msg("Invalid signer")]
    InvalidSigner,
}
