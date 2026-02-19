use anchor_lang::prelude::*;
use anchor_spl::token::{self, Token, TokenAccount, Transfer};
use orao_solana_vrf::program::OraoVrf;
use orao_solana_vrf::state::{NetworkState, RandomnessAccount};
use orao_solana_vrf::cpi::accounts::RequestV2;
use orao_solana_vrf::cpi::request_v2;

mod error;
mod state;

use error::FairDiceError;
use state::{BetState, GameConfig};

declare_id!("Dice111111111111111111111111111111111111111");

#[program]
pub mod fair_dice_game {
    use super::*;

    /// Initialize the game configuration and house vault
    /// Creates the config PDA and sets initial parameters
    pub fn initialize(
        ctx: Context<Initialize>,
        house_edge_bps: u16,
        vrf_timeout: u64,
    ) -> Result<()> {
        require!(
            house_edge_bps <= 1000,
            FairDiceError::InvalidHouseEdge
        ); // Max 10% house edge
        
        let config = &mut ctx.accounts.config;
        config.house_authority = ctx.accounts.house_authority.key();
        config.house_edge_bps = house_edge_bps;
        config.vrf_timeout = vrf_timeout;
        config.fee_wallet = ctx.accounts.fee_wallet.key();
        config.total_bets = 0;
        config.total_volume = 0;
        config.bump = ctx.bumps.config;
        
        msg!("Game initialized with house edge: {} bps", house_edge_bps);
        Ok(())
    }

    /// Place a bet and request VRF randomness
    /// Player transfers bet amount to vault, creates bet state, requests VRF
    pub fn place_bet(
        ctx: Context<PlaceBet>,
        target: u8,
        is_under: bool,
        bet_amount: u64,
    ) -> Result<()> {
        require!(
            target >= 1 && target <= 99,
            FairDiceError::InvalidTarget
        );
        require!(
            bet_amount > 0,
            FairDiceError::InvalidBetAmount
        );

        let config = &ctx.accounts.config;
        let clock = Clock::get()?;
        
        // Transfer bet amount from player to vault
        let cpi_accounts = Transfer {
            from: ctx.accounts.player_token_account.to_account_info(),
            to: ctx.accounts.vault_token_account.to_account_info(),
            authority: ctx.accounts.player.to_account_info(),
        };
        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_ctx = CpiContext::new(cpi_program, cpi_accounts);
        token::transfer(cpi_ctx, bet_amount)?;

        // Request VRF randomness from ORAO
        let vrf_seed = [
            ctx.accounts.player.key().as_ref(),
            &clock.unix_timestamp.to_le_bytes(),
            &bet_amount.to_le_bytes(),
            &[target, if is_under { 1 } else { 0 }],
        ]
        .concat();
        
        let mut seed = [0u8; 32];
        seed[..vrf_seed.len().min(32)].copy_from_slice(&vrf_seed[..vrf_seed.len().min(32)]);
        
        // CPI to ORAO VRF - request randomness
        let vrf_network_state = ctx.accounts.vrf_network_state.to_account_info();
        let vrf_treasury = ctx.accounts.vrf_treasury.to_account_info();
        let vrf_program = ctx.accounts.vrf_program.to_account_info();
        
        let vrf_request_ctx = CpiContext::new(
            vrf_program,
            RequestV2 {
                payer: ctx.accounts.player.to_account_info(),
                network_state: vrf_network_state,
                treasury: vrf_treasury,
                request: ctx.accounts.vrf_request.to_account_info(),
                system_program: ctx.accounts.system_program.to_account_info(),
            },
        );
        
        request_v2(vrf_request_ctx, seed)?;
        
        // Store bet state
        let bet_state = &mut ctx.accounts.bet_state;
        bet_state.player = ctx.accounts.player.key();
        bet_state.bet_amount = bet_amount;
        bet_state.target = target;
        bet_state.is_under = is_under;
        bet_state.vrf_request_id = ctx.accounts.vrf_request.key().to_bytes();
        bet_state.status = BetState::STATUS_PENDING;
        bet_state.random_result = None;
        bet_state.won = None;
        bet_state.payout = None;
        bet_state.placed_at = clock.unix_timestamp;
        bet_state.fulfilled_at = None;
        bet_state.bump = ctx.bumps.bet_state;

        // Update config statistics
        let config = &mut ctx.accounts.config;
        config.total_bets = config.total_bets.checked_add(1).ok_or(FairDiceError::MathOverflow)?;
        config.total_volume = config.total_volume.checked_add(bet_amount).ok_or(FairDiceError::MathOverflow)?;

        emit!(BetPlaced {
            player: bet_state.player,
            bet_amount,
            target,
            is_under,
            vrf_request: bet_state.vrf_request_id,
        });

        msg!(
            "Bet placed: player={}, amount={}, target={}, side={}",
            bet_state.player,
            bet_amount,
            target,
            if is_under { "under" } else { "over" }
        );

        Ok(())
    }

    /// Fulfill bet using VRF result
    /// Consumes VRF randomness, determines win/loss, calculates payout, transfers funds
    pub fn fulfill_bet(ctx: Context<FulfillBet>) -> Result<()> {
        let bet_state = &mut ctx.accounts.bet_state;
        let config = &ctx.accounts.config;
        let clock = Clock::get()?;

        require!(
            bet_state.status == BetState::STATUS_PENDING,
            FairDiceError::BetNotPending
        );

        // Check timeout
        require!(
            clock.unix_timestamp - bet_state.placed_at <= config.vrf_timeout as i64,
            FairDiceError::BetTimeout
        );

        // Get VRF result from ORAO
        // Parse the RandomnessAccount to get the random value
        let vrf_request_account = RandomnessAccount::try_deserialize(
            &mut &ctx.accounts.vrf_request.data.borrow()[..]
        ).map_err(|_| FairDiceError::InvalidVrfResult)?;
        
        // Check if VRF is fulfilled
        require!(
            vrf_request_account.fulfilled(),
            FairDiceError::VrfNotFulfilled
        );
        
        // Get the random value (32 bytes)
        let random_bytes = vrf_request_account.randomness();
        
        // Convert first 16 bytes to u128 for calculation
        let random_u128 = u128::from_le_bytes(
            random_bytes[..16].try_into().map_err(|_| FairDiceError::InvalidVrfResult)?
        );
        
        // Map to 0-99 range (dice roll)
        let random_result = (random_u128 % 100) as u8;
        
        require!(
            random_result < 100,
            FairDiceError::InvalidVrfResult
        );

        // Determine win/loss
        let won = if bet_state.is_under {
            random_result < bet_state.target
        } else {
            random_result > bet_state.target
        };

        // Calculate payout if won
        let payout = if won {
            // Payout multiplier = (100 / target_or_complement) * (1 - house_edge)
            let target_for_multiplier = if bet_state.is_under {
                bet_state.target
            } else {
                100 - bet_state.target
            };
            
            let multiplier_numerator = 10000u64; // 100 * 100 for precision
            let multiplier_denominator = target_for_multiplier as u64;
            let house_edge_factor = (10000u64 - config.house_edge_bps as u64);
            
            let payout_amount = bet_state
                .bet_amount
                .checked_mul(multiplier_numerator)
                .ok_or(FairDiceError::MathOverflow)?
                .checked_mul(house_edge_factor)
                .ok_or(FairDiceError::MathOverflow)?
                .checked_div(multiplier_denominator)
                .ok_or(FairDiceError::MathOverflow)?
                .checked_div(10000)
                .ok_or(FairDiceError::MathOverflow)?;
            
            // Ensure vault has enough funds
            require!(
                ctx.accounts.vault_token_account.amount >= payout_amount,
                FairDiceError::InsufficientHouseFunds
            );
            
            // Transfer payout to player
            let seeds = &[
                b"vault",
                ctx.accounts.config.key().as_ref(),
                &[ctx.accounts.config.bump],
            ];
            let signer = &[&seeds[..]];
            
            let cpi_accounts = Transfer {
                from: ctx.accounts.vault_token_account.to_account_info(),
                to: ctx.accounts.player_token_account.to_account_info(),
                authority: ctx.accounts.vault_authority.to_account_info(),
            };
            let cpi_program = ctx.accounts.token_program.to_account_info();
            let cpi_ctx = CpiContext::new_with_signer(cpi_program, cpi_accounts, signer);
            token::transfer(cpi_ctx, payout_amount)?;
            
            Some(payout_amount)
        } else {
            None
        };

        // Update bet state
        bet_state.status = BetState::STATUS_FULFILLED;
        bet_state.random_result = Some(random_result);
        bet_state.won = Some(won);
        bet_state.payout = payout;
        bet_state.fulfilled_at = Some(clock.unix_timestamp);

        emit!(BetFulfilled {
            player: bet_state.player,
            bet_amount: bet_state.bet_amount,
            random_result,
            won,
            payout: payout.unwrap_or(0),
        });

        msg!(
            "Bet fulfilled: player={}, result={}, won={}, payout={}",
            bet_state.player,
            random_result,
            won,
            payout.unwrap_or(0)
        );

        Ok(())
    }

    /// Withdraw house profits (house authority only)
    pub fn withdraw_house(
        ctx: Context<WithdrawHouse>,
        amount: u64,
    ) -> Result<()> {
        require!(
            ctx.accounts.house_authority.key() == ctx.accounts.config.house_authority,
            FairDiceError::Unauthorized
        );

        require!(
            ctx.accounts.vault_token_account.amount >= amount,
            FairDiceError::InsufficientHouseFunds
        );

        let seeds = &[
            b"vault",
            ctx.accounts.config.key().as_ref(),
            &[ctx.accounts.config.bump],
        ];
        let signer = &[&seeds[..]];

        let cpi_accounts = Transfer {
            from: ctx.accounts.vault_token_account.to_account_info(),
            to: ctx.accounts.house_token_account.to_account_info(),
            authority: ctx.accounts.vault_authority.to_account_info(),
        };
        let cpi_program = ctx.accounts.token_program.to_account_info();
        let cpi_ctx = CpiContext::new_with_signer(cpi_program, cpi_accounts, signer);
        token::transfer(cpi_ctx, amount)?;

        msg!("House withdrew {} lamports", amount);
        Ok(())
    }

    /// Update game configuration (house authority only)
    pub fn update_config(
        ctx: Context<UpdateConfig>,
        house_edge_bps: Option<u16>,
        vrf_timeout: Option<u64>,
        fee_wallet: Option<Pubkey>,
    ) -> Result<()> {
        require!(
            ctx.accounts.house_authority.key() == ctx.accounts.config.house_authority,
            FairDiceError::Unauthorized
        );

        let config = &mut ctx.accounts.config;

        if let Some(edge) = house_edge_bps {
            require!(
                edge <= 1000,
                FairDiceError::InvalidHouseEdge
            );
            config.house_edge_bps = edge;
        }

        if let Some(timeout) = vrf_timeout {
            config.vrf_timeout = timeout;
        }

        if let Some(fee) = fee_wallet {
            config.fee_wallet = fee;
        }

        msg!("Config updated");
        Ok(())
    }
}

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(
        init,
        payer = house_authority,
        space = GameConfig::SIZE,
        seeds = [b"config"],
        bump
    )]
    pub config: Account<'info, GameConfig>,
    
    #[account(mut)]
    pub house_authority: Signer<'info>,
    
    /// CHECK: Fee wallet for collecting fees
    pub fee_wallet: UncheckedAccount<'info>,
    
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct PlaceBet<'info> {
    #[account(
        seeds = [b"config"],
        bump = config.bump
    )]
    pub config: Account<'info, GameConfig>,
    
    #[account(mut)]
    pub player: Signer<'info>,
    
    #[account(
        mut,
        constraint = player_token_account.owner == player.key()
    )]
    pub player_token_account: Account<'info, TokenAccount>,
    
    #[account(
        mut,
        seeds = [b"vault", config.key().as_ref()],
        bump
    )]
    pub vault_token_account: Account<'info, TokenAccount>,
    
    #[account(
        init,
        payer = player,
        space = BetState::SIZE,
        seeds = [
            b"bet",
            player.key().as_ref(),
            &config.total_bets.to_le_bytes()
        ],
        bump
    )]
    pub bet_state: Account<'info, BetState>,
    
    /// CHECK: ORAO VRF network state
    #[account(
        constraint = vrf_network_state.key() == orao_solana_vrf::state::NETWORK_STATE_ID
    )]
    pub vrf_network_state: UncheckedAccount<'info>,
    
    /// CHECK: ORAO VRF treasury
    /// Note: In production, derive this from ORAO network state
    /// For mainnet/devnet, use the treasury address from ORAO docs
    #[account(mut)]
    pub vrf_treasury: UncheckedAccount<'info>,
    
    /// CHECK: ORAO VRF request account (will be created by ORAO)
    #[account(mut)]
    pub vrf_request: UncheckedAccount<'info>,
    
    pub vrf_program: Program<'info, OraoVrf>,
    
    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

#[derive(Accounts)]
pub struct FulfillBet<'info> {
    #[account(
        seeds = [b"config"],
        bump = config.bump
    )]
    pub config: Account<'info, GameConfig>,
    
    #[account(mut)]
    pub bet_state: Account<'info, BetState>,
    
    /// CHECK: ORAO VRF request account with fulfilled randomness
    #[account(mut)]
    pub vrf_request: UncheckedAccount<'info>,
    
    #[account(
        mut,
        seeds = [b"vault", config.key().as_ref()],
        bump
    )]
    pub vault_token_account: Account<'info, TokenAccount>,
    
    #[account(
        seeds = [b"vault", config.key().as_ref()],
        bump = config.bump
    )]
    /// CHECK: Vault authority PDA
    pub vault_authority: UncheckedAccount<'info>,
    
    #[account(mut)]
    pub player_token_account: Account<'info, TokenAccount>,
    
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct WithdrawHouse<'info> {
    #[account(
        seeds = [b"config"],
        bump = config.bump
    )]
    pub config: Account<'info, GameConfig>,
    
    #[account(mut)]
    pub house_authority: Signer<'info>,
    
    #[account(
        mut,
        seeds = [b"vault", config.key().as_ref()],
        bump
    )]
    pub vault_token_account: Account<'info, TokenAccount>,
    
    #[account(
        seeds = [b"vault", config.key().as_ref()],
        bump = config.bump
    )]
    /// CHECK: Vault authority PDA
    pub vault_authority: UncheckedAccount<'info>,
    
    #[account(mut)]
    pub house_token_account: Account<'info, TokenAccount>,
    
    pub token_program: Program<'info, Token>,
}

#[derive(Accounts)]
pub struct UpdateConfig<'info> {
    #[account(
        mut,
        seeds = [b"config"],
        bump = config.bump,
        constraint = house_authority.key() == config.house_authority @ FairDiceError::Unauthorized
    )]
    pub config: Account<'info, GameConfig>,
    
    pub house_authority: Signer<'info>,
}

#[event]
pub struct BetPlaced {
    pub player: Pubkey,
    pub bet_amount: u64,
    pub target: u8,
    pub is_under: bool,
    pub vrf_request: [u8; 32],
}

#[event]
pub struct BetFulfilled {
    pub player: Pubkey,
    pub bet_amount: u64,
    pub random_result: u8,
    pub won: bool,
    pub payout: u64,
}
