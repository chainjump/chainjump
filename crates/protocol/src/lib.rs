//! Fixed predicate and wire formats for the ETH-to-XMR intent swap guest.

#![forbid(unsafe_code)]

mod difficulty;
mod merkle;
mod monero;
mod witness;

#[cfg(test)]
mod predicate_tests;

pub use witness::{
    KeySelector, OutProofV2, PublicValues, Statement, Witness, MAX_BLOCK_LINKS, MAX_WITNESS_BYTES,
};

use difficulty::meets_difficulty;
use merkle::verify_tree_leaf;
use monero::{
    decode_mainnet_address, link_id, parse_hashing_blob, verify_miner_transaction, verify_payment,
};

#[cfg(test)]
use monero::{keccak256, AddressKind};

/// A deterministic predicate failure. Proofs only expose success or failure; the
/// variants are retained to make native tests and audits precise.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VerifyError {
    /// The private witness wire encoding is malformed, oversized, or has trailing bytes.
    Witness,
    /// A public statement field is outside the fixed protocol domain.
    Statement,
    /// The recipient address is malformed or is not a supported mainnet address.
    Address,
    /// The payment transaction representation is malformed or unsupported.
    PaymentTransaction,
    /// The selected outgoing-payment proof or recipient output is invalid.
    PaymentProof,
    /// The miner transaction is malformed or does not authenticate the required height.
    MinerTransaction,
    /// A transaction-tree proof has the wrong shape, index, count, or root.
    Inclusion,
    /// A hashing blob is malformed, unsupported, or linked incorrectly.
    BlockLink,
    /// The RandomX output does not meet the statement difficulty.
    Difficulty,
}

/// Parse and verify a witness, invoking `randomx` exactly once for the selected
/// work block after all bounded structural checks succeed.
///
/// The callback exists so native predicate tests can use deterministic outputs.
/// The deployed guest supplies [`randomx_sp1::hash`] directly.
pub fn verify_with_hasher<F>(encoded: &[u8], randomx: F) -> Result<PublicValues, VerifyError>
where
    F: FnOnce(&[u8; 32], &[u8]) -> [u8; 32],
{
    let witness = Witness::decode(encoded)?;
    witness.statement.validate()?;

    let address = decode_mainnet_address(&witness.statement.recipient_address)?;
    let txid = verify_payment(&witness, &address)?;

    let (miner_txid, payment_height) = verify_miner_transaction(&witness.miner_transaction)?;
    if payment_height < witness.statement.min_payment_height {
        return Err(VerifyError::MinerTransaction);
    }

    let payment_block = parse_hashing_blob(&witness.linked_blocks[0])?;
    // Leaf zero is the miner transaction. `verify_tree_leaf` checks the upper bound.
    if witness.payment_transaction_index == 0 {
        return Err(VerifyError::Inclusion);
    }

    let miner_root = verify_tree_leaf(
        miner_txid,
        0,
        payment_block.transaction_count,
        &witness.miner_path,
    )?;
    let payment_root = verify_tree_leaf(
        txid,
        witness.payment_transaction_index,
        payment_block.transaction_count,
        &witness.payment_path,
    )?;
    if miner_root != payment_block.transaction_root
        || payment_root != payment_block.transaction_root
    {
        return Err(VerifyError::Inclusion);
    }

    for pair in witness.linked_blocks.windows(2) {
        let next = parse_hashing_blob(&pair[1])?;
        if next.previous != link_id(&pair[0]) {
            return Err(VerifyError::BlockLink);
        }
    }

    // Decoding guarantees one to MAX_BLOCK_LINKS + 1 blobs. The payment blob
    // above and every successor in the loop have therefore all been parsed.
    let work_blob = &witness.linked_blocks[witness.linked_blocks.len() - 1];
    let output = randomx(&witness.randomx_key, work_blob);
    if !meets_difficulty(output, witness.statement.randomx_difficulty) {
        return Err(VerifyError::Difficulty);
    }

    Ok(PublicValues {
        statement: witness.statement,
        txid,
    })
}
