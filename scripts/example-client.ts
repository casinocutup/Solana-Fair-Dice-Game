/**
 * Example client script for interacting with the Fair Dice Game program
 * 
 * This demonstrates how to:
 * - Initialize the game
 * - Place bets
 * - Fulfill bets after VRF completion
 * - Query bet states
 * 
 * Usage:
 *   ts-node scripts/example-client.ts
 */

import * as anchor from "@coral-xyz/anchor";
import { Program } from "@coral-xyz/anchor";
import { FairDiceGame } from "../target/types/fair_dice_game";
import {
  Keypair,
  PublicKey,
  SystemProgram,
  LAMPORTS_PER_SOL,
  Connection,
  clusterApiUrl,
} from "@solana/web3.js";
import {
  TOKEN_PROGRAM_ID,
  ASSOCIATED_TOKEN_PROGRAM_ID,
  getAssociatedTokenAddress,
  getAccount,
} from "@solana/spl-token";

// ORAO VRF constants
const ORAO_VRF_PROGRAM_ID = new PublicKey(
  "VRFNUF9wYu1sLa178esKY4fBHtUqGX4qy6NxS2sSKnq"
);
const ORAO_NETWORK_STATE = new PublicKey(
  "J1RRetZ4YgKXxqjK8DURk2kL1T15vbLZmbCap8YvL3z"
);

// Helper functions
function getConfigPDA(programId: PublicKey): [PublicKey, number] {
  return PublicKey.findProgramAddressSync(
    [Buffer.from("config")],
    programId
  );
}

function getVaultPDA(config: PublicKey, programId: PublicKey): [PublicKey, number] {
  return PublicKey.findProgramAddressSync(
    [Buffer.from("vault"), config.toBuffer()],
    programId
  );
}

function getBetStatePDA(
  player: PublicKey,
  betNonce: number,
  programId: PublicKey
): [PublicKey, number] {
  return PublicKey.findProgramAddressSync(
    [
      Buffer.from("bet"),
      player.toBuffer(),
      new anchor.BN(betNonce).toArrayLike(Buffer, "le", 8),
    ],
    programId
  );
}

async function main() {
  // Setup connection
  const connection = new Connection(clusterApiUrl("devnet"), "confirmed");
  
  // Load program
  const programId = new PublicKey("Dice111111111111111111111111111111111111111"); // Replace with your deployed program ID
  const wallet = new anchor.Wallet(Keypair.generate()); // Replace with your wallet
  
  const provider = new anchor.AnchorProvider(
    connection,
    wallet,
    anchor.AnchorProvider.defaultOptions()
  );
  anchor.setProvider(provider);

  // Load IDL (you'll need to deploy first to get the actual IDL)
  // const program = new Program(idl, programId, provider) as Program<FairDiceGame>;
  // For now, we'll use workspace (requires anchor build)
  const program = anchor.workspace.FairDiceGame as Program<FairDiceGame>;

  console.log("🎲 Fair Dice Game Client Example");
  console.log("Program ID:", program.programId.toString());

  // Get PDAs
  const [config, configBump] = getConfigPDA(program.programId);
  const [vault] = getVaultPDA(config, program.programId);

  console.log("\n📊 Game Configuration:");
  console.log("Config PDA:", config.toString());
  console.log("Vault PDA:", vault.toString());

  // Example: Query game config
  try {
    const configAccount = await program.account.gameConfig.fetch(config);
    console.log("\n✅ Game Config Found:");
    console.log("  House Authority:", configAccount.houseAuthority.toString());
    console.log("  House Edge:", configAccount.houseEdgeBps.toNumber(), "bps");
    console.log("  VRF Timeout:", configAccount.vrfTimeout.toNumber(), "seconds");
    console.log("  Total Bets:", configAccount.totalBets.toNumber());
    console.log("  Total Volume:", configAccount.totalVolume.toNumber() / LAMPORTS_PER_SOL, "SOL");
  } catch (err) {
    console.log("\n⚠️  Game not initialized yet. Run initialize() first.");
  }

  // Example: Place a bet (commented out - requires actual wallet and VRF setup)
  /*
  const player = wallet.payer;
  const target = 50;
  const isUnder = true;
  const betAmount = new anchor.BN(0.1 * LAMPORTS_PER_SOL);
  const betNonce = 0;

  const [betState] = getBetStatePDA(player.publicKey, betNonce, program.programId);
  
  // Derive VRF request account (simplified - use actual ORAO derivation)
  const vrfRequest = Keypair.generate().publicKey;

  console.log("\n🎯 Placing bet...");
  console.log("  Target:", target);
  console.log("  Side:", isUnder ? "Under" : "Over");
  console.log("  Amount:", betAmount.toNumber() / LAMPORTS_PER_SOL, "SOL");

  try {
    const tx = await program.methods
      .placeBet(target, isUnder, betAmount)
      .accounts({
        config: config,
        player: player.publicKey,
        playerTokenAccount: player.publicKey, // For native SOL, use player's pubkey
        vaultTokenAccount: vault,
        betState: betState,
        vrfNetworkState: ORAO_NETWORK_STATE,
        vrfTreasury: ORAO_NETWORK_STATE, // In production, derive from network state
        vrfRequest: vrfRequest,
        vrfProgram: ORAO_VRF_PROGRAM_ID,
        tokenProgram: TOKEN_PROGRAM_ID,
        systemProgram: SystemProgram.programId,
      })
      .signers([player])
      .rpc();

    console.log("✅ Bet placed! Transaction:", tx);

    // Wait for VRF fulfillment (in production, poll or use webhooks)
    console.log("\n⏳ Waiting for VRF fulfillment...");
    await new Promise(resolve => setTimeout(resolve, 5000));

    // Fulfill bet
    console.log("\n🎲 Fulfilling bet...");
    const fulfillTx = await program.methods
      .fulfillBet()
      .accounts({
        config: config,
        betState: betState,
        vrfRequest: vrfRequest,
        vaultTokenAccount: vault,
        vaultAuthority: vault, // PDA signer
        playerTokenAccount: player.publicKey,
        tokenProgram: TOKEN_PROGRAM_ID,
      })
      .rpc();

    console.log("✅ Bet fulfilled! Transaction:", fulfillTx);

    // Query bet result
    const betStateAccount = await program.account.betState.fetch(betState);
    console.log("\n📊 Bet Result:");
    console.log("  Random Result:", betStateAccount.randomResult);
    console.log("  Won:", betStateAccount.won ? "Yes 🎉" : "No 😢");
    console.log("  Payout:", betStateAccount.payout?.toNumber() / LAMPORTS_PER_SOL || 0, "SOL");

  } catch (err) {
    console.error("❌ Error:", err);
  }
  */

  console.log("\n✨ Example complete!");
  console.log("\n💡 Tips:");
  console.log("  - Replace wallet with your actual keypair");
  console.log("  - Deploy program first: anchor deploy");
  console.log("  - Initialize game: call initialize() instruction");
  console.log("  - For VRF, ensure ORAO network is available on your cluster");
}

main().catch(console.error);
