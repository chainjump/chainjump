//! Fixed predicate and wire formats for the ETH-to-XMR intent swap guest.

#![forbid(unsafe_code)]

mod difficulty;
mod merkle;
mod monero;
mod witness;

#[cfg(test)]
mod predicate_tests;

pub use difficulty::meets_difficulty;
pub use merkle::{tree_hash, verify_tree_leaf};
pub use monero::{decode_mainnet_address, keccak256, AddressKind, DecodedAddress};
pub use witness::{
    KeySelector, OutProofV2, PublicValues, Statement, Witness, MAX_BLOCK_LINKS, MAX_WITNESS_BYTES,
};

use monero::{link_id, parse_hashing_blob, verify_miner_transaction, verify_payment};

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
    if encoded.len() > MAX_WITNESS_BYTES {
        return Err(VerifyError::Witness);
    }
    let witness = Witness::decode(encoded)?;
    witness.statement.validate()?;

    let address = decode_mainnet_address(&witness.statement.recipient_address)
        .map_err(|_| VerifyError::Address)?;
    let txid = verify_payment(&witness, &address)?;

    let (miner_txid, payment_height) = verify_miner_transaction(&witness.miner_transaction)?;
    if payment_height < witness.statement.min_payment_height {
        return Err(VerifyError::MinerTransaction);
    }

    if witness.linked_blocks.is_empty() || witness.linked_blocks.len() > (MAX_BLOCK_LINKS + 1) {
        return Err(VerifyError::BlockLink);
    }

    let payment_block = parse_hashing_blob(&witness.linked_blocks[0])?;
    if witness.payment_transaction_index == 0
        || witness.payment_transaction_index >= payment_block.transaction_count
    {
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

    let work_blob = witness.linked_blocks.last().ok_or(VerifyError::BlockLink)?;
    // Parse the work blob even when there is only one block. Every supplied blob
    // is therefore canonical and in the pinned RandomX-era version set.
    parse_hashing_blob(work_blob)?;
    let output = randomx(&witness.randomx_key, work_blob);
    if !meets_difficulty(output, witness.statement.randomx_difficulty) {
        return Err(VerifyError::Difficulty);
    }

    Ok(PublicValues {
        statement: witness.statement,
        txid,
    })
}
