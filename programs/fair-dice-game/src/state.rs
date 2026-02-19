use anchor_lang::prelude::*;
use anchor_spl::token::TokenAccount;

/// Game configuration account storing house settings
#[account]
#[derive(Default)]
pub struct GameConfig {
    /// House authority (can update config and withdraw)
    pub house_authority: Pubkey,
    
    /// House edge in basis points (e.g., 200 = 2%)
    pub house_edge_bps: u16,
    
    /// VRF request timeout in seconds (default 300 = 5 minutes)
    pub vrf_timeout: u64,
    
    /// Fee wallet for collecting fees
    pub fee_wallet: Pubkey,
    
    /// Total bets placed (for statistics)
    pub total_bets: u64,
    
    /// Total volume (for statistics)
    pub total_volume: u64,
    
    /// Bump seed for PDA
    pub bump: u8,
}

impl GameConfig {
    pub const SIZE: usize = 8 + // discriminator
        32 + // house_authority
        2 + // house_edge_bps
        8 + // vrf_timeout
        32 + // fee_wallet
        8 + // total_bets
        8 + // total_volume
        1; // bump
}

/// Bet state account storing individual bet information
#[account]
pub struct BetState {
    /// Player who placed the bet
    pub player: Pubkey,
    
    /// Bet amount in lamports (or token amount)
    pub bet_amount: u64,
    
    /// Target number (1-99)
    pub target: u8,
    
    /// Side: true = under, false = over
    pub is_under: bool,
    
    /// VRF request ID (from ORAO)
    pub vrf_request_id: [u8; 32],
    
    /// Bet status: 0 = pending, 1 = fulfilled, 2 = refunded
    pub status: u8,
    
    /// Random result (0-99) after VRF fulfillment
    pub random_result: Option<u8>,
    
    /// Whether player won
    pub won: Option<bool>,
    
    /// Payout amount (if won)
    pub payout: Option<u64>,
    
    /// Timestamp when bet was placed
    pub placed_at: i64,
    
    /// Timestamp when bet was fulfilled
    pub fulfilled_at: Option<i64>,
    
    /// Bump seed for PDA
    pub bump: u8,
}

impl BetState {
    pub const SIZE: usize = 8 + // discriminator
        32 + // player
        8 + // bet_amount
        1 + // target
        1 + // is_under
        32 + // vrf_request_id
        1 + // status
        1 + 1 + // random_result (Option<u8>)
        1 + 1 + // won (Option<bool>)
        1 + 8 + // payout (Option<u64>)
        8 + // placed_at
        1 + 8 + // fulfilled_at (Option<i64>)
        1; // bump
    
    pub const STATUS_PENDING: u8 = 0;
    pub const STATUS_FULFILLED: u8 = 1;
    pub const STATUS_REFUNDED: u8 = 2;
}
