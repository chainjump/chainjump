use crate::VerifyError;

/// The maximum number of commitment links after the payment block.
pub const MAX_BLOCK_LINKS: usize = 64;
/// A hard cap applied before parsing the guest's single private vector.
pub const MAX_WITNESS_BYTES: usize = 2_500_000;
const MAX_TRANSACTION_PART_BYTES: usize = 1_000_000;
const MAX_HASHING_BLOB_BYTES: usize = 128;
const MAX_TREE_PATH: usize = 64;

/// The five fields reconstructed from contract state.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Statement {
    /// Deployment-domain swap identifier.
    pub swap_id: [u8; 32],
    /// Exact 95-byte ASCII Monero address.
    pub recipient_address: [u8; 95],
    /// Awarded amount in atomic XMR units.
    pub winning_xmr_amount: u64,
    /// Minimum acceptable payment-block height.
    pub min_payment_height: u64,
    /// RandomX target rarity.
    pub randomx_difficulty: u128,
}

impl Statement {
    pub(crate) fn validate(&self) -> Result<(), VerifyError> {
        if self.winning_xmr_amount == 0
            || self.min_payment_height == 0
            || self.randomx_difficulty == 0
        {
            return Err(VerifyError::Statement);
        }
        Ok(())
    }
}

/// Selects the transaction public key authenticated by the one supplied proof tuple.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum KeySelector {
    /// Use the unique primary transaction public key.
    Primary = 0,
    /// Use the additional transaction public key at the claimed output index.
    Additional = 1,
}

/// The decoded tuple carried by one Monero `OutProofV2` entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct OutProofV2 {
    /// Authenticated Diffie-Hellman shared point.
    pub shared_secret: [u8; 32],
    /// Schnorr challenge scalar.
    pub c: [u8; 32],
    /// Schnorr response scalar.
    pub r: [u8; 32],
}

/// Complete private input to the fixed guest.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Witness {
    pub statement: Statement,
    pub payment_prefix: Vec<u8>,
    pub rct_base: Vec<u8>,
    pub prunable_hash: [u8; 32],
    pub output_index: u64,
    pub key_selector: KeySelector,
    pub out_proof: OutProofV2,
    pub miner_transaction: Vec<u8>,
    pub payment_transaction_index: u64,
    pub miner_path: Vec<[u8; 32]>,
    pub payment_path: Vec<[u8; 32]>,
    pub linked_blocks: Vec<Vec<u8>>,
    pub randomx_key: [u8; 32],
}

impl Witness {
    /// Decode the canonical, fixed-width-length-prefixed private witness format.
    pub fn decode(encoded: &[u8]) -> Result<Self, VerifyError> {
        if encoded.len() > MAX_WITNESS_BYTES {
            return Err(VerifyError::Witness);
        }
        let mut reader = Reader::new(encoded);
        let statement = Statement {
            swap_id: reader.array()?,
            recipient_address: reader.array()?,
            winning_xmr_amount: reader.u64()?,
            min_payment_height: reader.u64()?,
            randomx_difficulty: reader.u128()?,
        };
        let payment_prefix = reader.vec(MAX_TRANSACTION_PART_BYTES)?;
        let rct_base = reader.vec(MAX_TRANSACTION_PART_BYTES)?;
        let prunable_hash = reader.array()?;
        let output_index = reader.u64()?;
        let key_selector = match reader.byte()? {
            0 => KeySelector::Primary,
            1 => KeySelector::Additional,
            _ => return Err(VerifyError::Witness),
        };
        let out_proof = OutProofV2 {
            shared_secret: reader.array()?,
            c: reader.array()?,
            r: reader.array()?,
        };
        let miner_transaction = reader.vec(MAX_TRANSACTION_PART_BYTES)?;
        let payment_transaction_index = reader.u64()?;
        let miner_path = reader.hashes(MAX_TREE_PATH)?;
        let payment_path = reader.hashes(MAX_TREE_PATH)?;
        let block_count = reader.count(MAX_BLOCK_LINKS + 1)?;
        if block_count == 0 {
            return Err(VerifyError::Witness);
        }
        let mut linked_blocks = Vec::with_capacity(block_count);
        for _ in 0..block_count {
            linked_blocks.push(reader.vec(MAX_HASHING_BLOB_BYTES)?);
        }
        let randomx_key = reader.array()?;
        reader.finish()?;
        Ok(Self {
            statement,
            payment_prefix,
            rct_base,
            prunable_hash,
            output_index,
            key_selector,
            out_proof,
            miner_transaction,
            payment_transaction_index,
            miner_path,
            payment_path,
            linked_blocks,
            randomx_key,
        })
    }

    /// Encode the private witness format consumed by [`Witness::decode`].
    pub fn encode(&self) -> Result<Vec<u8>, VerifyError> {
        if self.payment_prefix.len() > MAX_TRANSACTION_PART_BYTES
            || self.rct_base.len() > MAX_TRANSACTION_PART_BYTES
            || self.miner_transaction.len() > MAX_TRANSACTION_PART_BYTES
            || self.miner_path.len() > MAX_TREE_PATH
            || self.payment_path.len() > MAX_TREE_PATH
            || self.linked_blocks.is_empty()
            || self.linked_blocks.len() > MAX_BLOCK_LINKS + 1
            || self
                .linked_blocks
                .iter()
                .any(|block| block.len() > MAX_HASHING_BLOB_BYTES)
        {
            return Err(VerifyError::Witness);
        }
        let mut out = Vec::new();
        out.extend_from_slice(&self.statement.swap_id);
        out.extend_from_slice(&self.statement.recipient_address);
        out.extend_from_slice(&self.statement.winning_xmr_amount.to_le_bytes());
        out.extend_from_slice(&self.statement.min_payment_height.to_le_bytes());
        out.extend_from_slice(&self.statement.randomx_difficulty.to_le_bytes());
        put_vec(&mut out, &self.payment_prefix);
        put_vec(&mut out, &self.rct_base);
        out.extend_from_slice(&self.prunable_hash);
        out.extend_from_slice(&self.output_index.to_le_bytes());
        out.push(self.key_selector as u8);
        out.extend_from_slice(&self.out_proof.shared_secret);
        out.extend_from_slice(&self.out_proof.c);
        out.extend_from_slice(&self.out_proof.r);
        put_vec(&mut out, &self.miner_transaction);
        out.extend_from_slice(&self.payment_transaction_index.to_le_bytes());
        put_hashes(&mut out, &self.miner_path);
        put_hashes(&mut out, &self.payment_path);
        put_count(&mut out, self.linked_blocks.len());
        for block in &self.linked_blocks {
            put_vec(&mut out, block);
        }
        out.extend_from_slice(&self.randomx_key);
        if out.len() > MAX_WITNESS_BYTES {
            return Err(VerifyError::Witness);
        }
        Ok(out)
    }
}

/// Values committed by the guest in standard Solidity ABI form.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PublicValues {
    pub statement: Statement,
    pub txid: [u8; 32],
}

impl PublicValues {
    /// Encode exactly `abi.encode(bytes32,bytes,uint64,uint64,uint128,bytes32)`.
    pub fn abi_encode(&self) -> Vec<u8> {
        const HEAD: usize = 6 * 32;
        const TAIL: usize = 32 + 96;
        let mut out = vec![0u8; HEAD + TAIL];
        out[0..32].copy_from_slice(&self.statement.swap_id);
        put_be_usize(&mut out[32..64], HEAD);
        out[88..96].copy_from_slice(&self.statement.winning_xmr_amount.to_be_bytes());
        out[120..128].copy_from_slice(&self.statement.min_payment_height.to_be_bytes());
        out[144..160].copy_from_slice(&self.statement.randomx_difficulty.to_be_bytes());
        out[160..192].copy_from_slice(&self.txid);
        put_be_usize(&mut out[HEAD..HEAD + 32], 95);
        out[HEAD + 32..HEAD + 127].copy_from_slice(&self.statement.recipient_address);
        out
    }
}

fn put_be_usize(slot: &mut [u8], value: usize) {
    let encoded = (value as u64).to_be_bytes();
    slot[24..].copy_from_slice(&encoded);
}

fn put_count(out: &mut Vec<u8>, value: usize) {
    // `Witness::encode` bounds every encoded collection well below u32::MAX.
    out.extend_from_slice(&(value as u32).to_le_bytes());
}

fn put_vec(out: &mut Vec<u8>, value: &[u8]) {
    put_count(out, value.len());
    out.extend_from_slice(value);
}

fn put_hashes(out: &mut Vec<u8>, hashes: &[[u8; 32]]) {
    put_count(out, hashes.len());
    for hash in hashes {
        out.extend_from_slice(hash);
    }
}

struct Reader<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], VerifyError> {
        let end = self
            .position
            .checked_add(length)
            .ok_or(VerifyError::Witness)?;
        let result = self
            .bytes
            .get(self.position..end)
            .ok_or(VerifyError::Witness)?;
        self.position = end;
        Ok(result)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], VerifyError> {
        self.take(N)?.try_into().map_err(|_| VerifyError::Witness)
    }

    fn byte(&mut self) -> Result<u8, VerifyError> {
        Ok(self.take(1)?[0])
    }

    fn u32(&mut self) -> Result<u32, VerifyError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    fn u64(&mut self) -> Result<u64, VerifyError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    fn u128(&mut self) -> Result<u128, VerifyError> {
        Ok(u128::from_le_bytes(self.array()?))
    }

    fn count(&mut self, maximum: usize) -> Result<usize, VerifyError> {
        let count = usize::try_from(self.u32()?).map_err(|_| VerifyError::Witness)?;
        if count > maximum {
            return Err(VerifyError::Witness);
        }
        Ok(count)
    }

    fn vec(&mut self, maximum: usize) -> Result<Vec<u8>, VerifyError> {
        let length = self.count(maximum)?;
        Ok(self.take(length)?.to_vec())
    }

    fn hashes(&mut self, maximum: usize) -> Result<Vec<[u8; 32]>, VerifyError> {
        let count = self.count(maximum)?;
        let mut hashes = Vec::with_capacity(count);
        for _ in 0..count {
            hashes.push(self.array()?);
        }
        Ok(hashes)
    }

    fn finish(self) -> Result<(), VerifyError> {
        if self.position == self.bytes.len() {
            Ok(())
        } else {
            Err(VerifyError::Witness)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PublicValues, Statement};

    #[test]
    fn abi_layout_has_exact_dynamic_offset_and_padding() {
        let values = PublicValues {
            statement: Statement {
                swap_id: [0x11; 32],
                recipient_address: [b'A'; 95],
                winning_xmr_amount: 0x0102_0304_0506_0708,
                min_payment_height: 0x1112_1314_1516_1718,
                randomx_difficulty: 0x0102_0304_0506_0708_1112_1314_1516_1718,
            },
            txid: [0x22; 32],
        };
        let encoded = values.abi_encode();
        assert_eq!(encoded.len(), 320);
        assert_eq!(&encoded[..32], &[0x11; 32]);
        assert_eq!(encoded[63], 192);
        assert_eq!(&encoded[88..96], &0x0102_0304_0506_0708u64.to_be_bytes());
        assert_eq!(&encoded[160..192], &[0x22; 32]);
        assert_eq!(encoded[223], 95);
        assert_eq!(&encoded[224..319], &[b'A'; 95]);
        assert_eq!(encoded[319], 0);
    }
}
