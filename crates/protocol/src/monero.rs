use curve25519_dalek::{
    constants::ED25519_BASEPOINT_POINT,
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
    traits::IsIdentity,
};
use tiny_keccak::{Hasher, Keccak};

use crate::{KeySelector, OutProofV2, VerifyError, Witness};

const MAX_INPUTS: usize = 16_384;
const MAX_OUTPUTS: usize = 16_384;
const MAX_RING_MEMBERS: usize = 16_384;
const MAX_EXTRA_BYTES: usize = 65_536;
const MAINNET_STANDARD_PREFIX: u8 = 18;
const MAINNET_SUBADDRESS_PREFIX: u8 = 42;
const RCT_TYPE_CLSAG: u64 = 5;
const RCT_TYPE_BULLETPROOF_PLUS: u64 = 6;
const H_BYTES: [u8; 32] = [
    0x8b, 0x65, 0x59, 0x70, 0x15, 0x37, 0x99, 0xaf, 0x2a, 0xea, 0xdc, 0x9f, 0xf1, 0xad, 0xd0, 0xea,
    0x6c, 0x72, 0x51, 0xd5, 0x41, 0x54, 0xcf, 0xa9, 0x2c, 0x17, 0x3a, 0x0d, 0xd3, 0x9c, 0x1f, 0x94,
];
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

/// A supported address kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum AddressKind {
    /// Mainnet standard address (network byte 18).
    Standard,
    /// Mainnet subaddress (network byte 42).
    Subaddress,
}

/// Fully decoded and curve-validated address material.
#[derive(Clone, Debug)]
pub struct DecodedAddress {
    /// Address family used by the outgoing-proof equation.
    pub kind: AddressKind,
    /// Public spend key.
    pub spend: EdwardsPoint,
    /// Public view key.
    pub view: EdwardsPoint,
}

/// Compute Monero's `cn_fast_hash` (Keccak-256, not SHA3-256).
pub fn keccak256(input: &[u8]) -> [u8; 32] {
    let mut output = [0u8; 32];
    let mut hasher = Keccak::v256();
    hasher.update(input);
    hasher.finalize(&mut output);
    output
}

/// Decode exactly one 95-character mainnet standard address or subaddress.
pub fn decode_mainnet_address(address: &[u8; 95]) -> Result<DecodedAddress, VerifyError> {
    let mut decoded = [0u8; 69];
    for block in 0..8 {
        decode_base58_block(
            &address[block * 11..(block + 1) * 11],
            &mut decoded[block * 8..(block + 1) * 8],
        )?;
    }
    decode_base58_block(&address[88..95], &mut decoded[64..69])?;

    let checksum = keccak256(&decoded[..65]);
    if decoded[65..69] != checksum[..4] {
        return Err(VerifyError::Address);
    }
    let kind = match decoded[0] {
        MAINNET_STANDARD_PREFIX => AddressKind::Standard,
        MAINNET_SUBADDRESS_PREFIX => AddressKind::Subaddress,
        _ => return Err(VerifyError::Address),
    };
    let spend = decode_prime_point(decoded[1..33].try_into().unwrap(), false)
        .map_err(|_| VerifyError::Address)?;
    let view = decode_prime_point(decoded[33..65].try_into().unwrap(), false)
        .map_err(|_| VerifyError::Address)?;
    Ok(DecodedAddress { kind, spend, view })
}

fn decode_base58_block(encoded: &[u8], output: &mut [u8]) -> Result<(), VerifyError> {
    let expected_encoded = match output.len() {
        1 => 2,
        2 => 3,
        3 => 5,
        4 => 6,
        5 => 7,
        6 => 9,
        7 => 10,
        8 => 11,
        _ => return Err(VerifyError::Address),
    };
    if encoded.len() != expected_encoded {
        return Err(VerifyError::Address);
    }

    let mut value = 0u64;
    for character in encoded {
        let digit = BASE58_ALPHABET
            .iter()
            .position(|candidate| candidate == character)
            .ok_or(VerifyError::Address)? as u64;
        value = value
            .checked_mul(58)
            .and_then(|current| current.checked_add(digit))
            .ok_or(VerifyError::Address)?;
    }
    if output.len() < 8 && value >= (1u64 << (8 * output.len())) {
        return Err(VerifyError::Address);
    }
    for byte in output.iter_mut().rev() {
        *byte = value as u8;
        value >>= 8;
    }

    // Reject alternate/overlong block encodings even if they decode to the
    // same integer.
    let mut canonical = vec![BASE58_ALPHABET[0]; expected_encoded];
    let mut value = output
        .iter()
        .fold(0u64, |current, byte| (current << 8) | (*byte as u64));
    for character in canonical.iter_mut().rev() {
        *character = BASE58_ALPHABET[(value % 58) as usize];
        value /= 58;
    }
    if canonical != encoded {
        return Err(VerifyError::Address);
    }
    Ok(())
}

#[derive(Clone, Debug)]
struct Output {
    amount: u64,
    key: [u8; 32],
    view_tag: Option<u8>,
}

#[derive(Clone, Debug)]
struct ParsedPrefix {
    outputs: Vec<Output>,
    extra: Vec<u8>,
    input_count: usize,
    generator_height: Option<u64>,
    prefix_length: usize,
}

#[derive(Clone, Copy)]
enum PrefixKind {
    Payment,
    Miner,
}

struct ExtraKeys {
    primary: [u8; 32],
    additional: Option<Vec<[u8; 32]>>,
}

struct SelectedRct {
    encrypted_amount: [u8; 8],
    commitment: [u8; 32],
}

/// The authenticated fields extracted from one canonical hashing blob.
pub(crate) struct HashingBlob {
    pub previous: [u8; 32],
    pub transaction_root: [u8; 32],
    pub transaction_count: u64,
}

pub(crate) fn verify_payment(
    witness: &Witness,
    address: &DecodedAddress,
) -> Result<[u8; 32], VerifyError> {
    let statement = &witness.statement;
    let mut prefix_reader = Cursor::new(&witness.payment_prefix);
    let prefix = parse_prefix(&mut prefix_reader, PrefixKind::Payment)?;
    prefix_reader
        .finish()
        .map_err(|_| VerifyError::PaymentTransaction)?;
    let output_index = usize::try_from(witness.output_index)
        .ok()
        .filter(|index| *index < prefix.outputs.len())
        .ok_or(VerifyError::PaymentTransaction)?;
    let selected_rct = parse_rct_base(
        &witness.rct_base,
        prefix.input_count,
        prefix.outputs.len(),
        output_index,
    )?;

    let txid = pruned_transaction_id(
        &witness.payment_prefix,
        &witness.rct_base,
        witness.prunable_hash,
    );

    let keys = parse_extra_keys(&prefix.extra, prefix.outputs.len())?;
    let selected_tx_key = match witness.key_selector {
        KeySelector::Primary => keys.primary,
        KeySelector::Additional => *keys
            .additional
            .as_ref()
            .and_then(|keys| keys.get(output_index))
            .ok_or(VerifyError::PaymentProof)?,
    };
    let tx_key = decode_prime_point(selected_tx_key, false)?;
    let shared = decode_prime_point(witness.out_proof.shared_secret, false)?;
    verify_out_proof(
        statement.swap_id,
        txid,
        address,
        tx_key,
        shared,
        &witness.out_proof,
    )?;

    let derivation = shared.mul_by_cofactor().compress().to_bytes();
    let mut derivation_input = derivation.to_vec();
    write_varint(output_index as u64, &mut derivation_input);
    let shared_scalar = hash_to_scalar(&derivation_input);
    let expected_output = address.spend + ED25519_BASEPOINT_POINT * shared_scalar;
    let selected_output = &prefix.outputs[output_index];
    if selected_output.amount != 0 || expected_output.compress().to_bytes() != selected_output.key {
        return Err(VerifyError::PaymentProof);
    }
    if let Some(actual_tag) = selected_output.view_tag {
        let mut tag_input = b"view_tag".to_vec();
        tag_input.extend_from_slice(&derivation_input);
        if keccak256(&tag_input)[0] != actual_tag {
            return Err(VerifyError::PaymentProof);
        }
    }

    let mut amount_mask_input = b"amount".to_vec();
    amount_mask_input.extend_from_slice(&shared_scalar.to_bytes());
    let amount_mask = keccak256(&amount_mask_input);
    let mut amount_bytes = selected_rct.encrypted_amount;
    for (byte, mask) in amount_bytes.iter_mut().zip(amount_mask) {
        *byte ^= mask;
    }
    let amount = u64::from_le_bytes(amount_bytes);
    if amount < statement.winning_xmr_amount {
        return Err(VerifyError::PaymentProof);
    }

    let mut commitment_mask_input = b"commitment_mask".to_vec();
    commitment_mask_input.extend_from_slice(&shared_scalar.to_bytes());
    let mask = hash_to_scalar(&commitment_mask_input);
    let h = decode_prime_point(H_BYTES, true)?;
    let expected_commitment = ED25519_BASEPOINT_POINT * mask + h * Scalar::from(amount);
    let actual_commitment = decode_prime_point(selected_rct.commitment, true)?;
    if expected_commitment != actual_commitment
        || expected_commitment.compress().to_bytes() != selected_rct.commitment
    {
        return Err(VerifyError::PaymentProof);
    }
    Ok(txid)
}

fn pruned_transaction_id(
    prefix_blob: &[u8],
    rct_base_blob: &[u8],
    prunable_hash: [u8; 32],
) -> [u8; 32] {
    let mut tx_hash_input = [0u8; 96];
    tx_hash_input[..32].copy_from_slice(&keccak256(prefix_blob));
    tx_hash_input[32..64].copy_from_slice(&keccak256(rct_base_blob));
    tx_hash_input[64..].copy_from_slice(&prunable_hash);
    keccak256(&tx_hash_input)
}

fn verify_out_proof(
    swap_id: [u8; 32],
    txid: [u8; 32],
    address: &DecodedAddress,
    tx_key: EdwardsPoint,
    shared: EdwardsPoint,
    proof: &OutProofV2,
) -> Result<(), VerifyError> {
    let c = canonical_scalar(proof.c)?;
    let r = canonical_scalar(proof.r)?;
    let proof_base = match address.kind {
        AddressKind::Standard => ED25519_BASEPOINT_POINT,
        AddressKind::Subaddress => address.spend,
    };
    let x = tx_key * c + proof_base * r;
    let y = shared * c + address.view * r;

    let mut message = Vec::with_capacity(32 + 15 + 64);
    message.extend_from_slice(&txid);
    message.extend_from_slice(b"ETH-XMR-SWAP/1:");
    for byte in swap_id {
        message.push(hex_nibble(byte >> 4));
        message.push(hex_nibble(byte & 0x0f));
    }
    let message_hash = keccak256(&message);
    let separator = keccak256(b"TXPROOF_V2");

    let mut challenge_input = [0u8; 256];
    challenge_input[..32].copy_from_slice(&message_hash);
    challenge_input[32..64].copy_from_slice(&proof.shared_secret);
    challenge_input[64..96].copy_from_slice(&x.compress().to_bytes());
    challenge_input[96..128].copy_from_slice(&y.compress().to_bytes());
    challenge_input[128..160].copy_from_slice(&separator);
    challenge_input[160..192].copy_from_slice(&tx_key.compress().to_bytes());
    challenge_input[192..224].copy_from_slice(&address.view.compress().to_bytes());
    if address.kind == AddressKind::Subaddress {
        challenge_input[224..].copy_from_slice(&address.spend.compress().to_bytes());
    }
    if hash_to_scalar(&challenge_input) != c {
        return Err(VerifyError::PaymentProof);
    }
    Ok(())
}

fn hex_nibble(value: u8) -> u8 {
    match value {
        0..=9 => b'0' + value,
        10..=15 => b'a' + value - 10,
        _ => unreachable!(),
    }
}

fn parse_rct_base(
    blob: &[u8],
    _input_count: usize,
    output_count: usize,
    selected: usize,
) -> Result<SelectedRct, VerifyError> {
    let mut reader = Cursor::new(blob);
    let rct_type = reader
        .varint()
        .map_err(|_| VerifyError::PaymentTransaction)?;
    if rct_type != RCT_TYPE_CLSAG && rct_type != RCT_TYPE_BULLETPROOF_PLUS {
        return Err(VerifyError::PaymentTransaction);
    }
    // Transaction fee.
    reader
        .varint()
        .map_err(|_| VerifyError::PaymentTransaction)?;

    let mut encrypted_amount = [0u8; 8];
    for index in 0..output_count {
        let amount: [u8; 8] = reader
            .array()
            .map_err(|_| VerifyError::PaymentTransaction)?;
        if index == selected {
            encrypted_amount = amount;
        }
    }
    let mut commitment = [0u8; 32];
    for index in 0..output_count {
        let candidate: [u8; 32] = reader
            .array()
            .map_err(|_| VerifyError::PaymentTransaction)?;
        if index == selected {
            commitment = candidate;
        }
    }
    reader
        .finish()
        .map_err(|_| VerifyError::PaymentTransaction)?;
    Ok(SelectedRct {
        encrypted_amount,
        commitment,
    })
}

fn parse_prefix(reader: &mut Cursor<'_>, kind: PrefixKind) -> Result<ParsedPrefix, VerifyError> {
    let error = match kind {
        PrefixKind::Payment => VerifyError::PaymentTransaction,
        PrefixKind::Miner => VerifyError::MinerTransaction,
    };
    if reader.varint().map_err(|_| error)? != 2 {
        return Err(error);
    }
    let unlock_time = reader.varint().map_err(|_| error)?;
    if matches!(kind, PrefixKind::Payment) && unlock_time != 0 {
        return Err(error);
    }

    let input_count =
        bounded_count(reader.varint().map_err(|_| error)?, MAX_INPUTS, false).map_err(|_| error)?;
    let mut generator_height = None;
    let mut generator_count = 0usize;
    let mut key_input_count = 0usize;
    for _ in 0..input_count {
        match reader.byte().map_err(|_| error)? {
            0xff => {
                generator_count += 1;
                let height = reader.varint().map_err(|_| error)?;
                generator_height = Some(height);
            }
            0x02 => {
                key_input_count += 1;
                reader.varint().map_err(|_| error)?; // clear amount
                let offsets =
                    bounded_count(reader.varint().map_err(|_| error)?, MAX_RING_MEMBERS, false)
                        .map_err(|_| error)?;
                for _ in 0..offsets {
                    reader.varint().map_err(|_| error)?;
                }
                reader.take(32).map_err(|_| error)?; // key image
            }
            _ => return Err(error),
        }
    }
    match kind {
        PrefixKind::Payment if generator_count != 0 || key_input_count != input_count => {
            return Err(error)
        }
        PrefixKind::Miner if generator_count != 1 || key_input_count != 0 || input_count != 1 => {
            return Err(error)
        }
        _ => {}
    }

    let output_count = bounded_count(reader.varint().map_err(|_| error)?, MAX_OUTPUTS, false)
        .map_err(|_| error)?;
    let mut outputs = Vec::with_capacity(output_count);
    for _ in 0..output_count {
        let amount = reader.varint().map_err(|_| error)?;
        let target = reader.byte().map_err(|_| error)?;
        let key = reader.array().map_err(|_| error)?;
        let view_tag = match target {
            0x02 => None,
            0x03 => Some(reader.byte().map_err(|_| error)?),
            _ => return Err(error),
        };
        outputs.push(Output {
            amount,
            key,
            view_tag,
        });
    }
    let extra_length = bounded_count(reader.varint().map_err(|_| error)?, MAX_EXTRA_BYTES, true)
        .map_err(|_| error)?;
    let extra = reader.take(extra_length).map_err(|_| error)?.to_vec();
    Ok(ParsedPrefix {
        outputs,
        extra,
        input_count,
        generator_height,
        prefix_length: reader.position,
    })
}

fn parse_extra_keys(extra: &[u8], output_count: usize) -> Result<ExtraKeys, VerifyError> {
    let mut reader = Cursor::new(extra);
    let mut primary = None;
    let mut additional = None;
    while !reader.is_finished() {
        match reader.byte().map_err(|_| VerifyError::PaymentTransaction)? {
            0x00 => {
                // Monero padding consumes the remainder and is capped at 255
                // bytes. A following nonzero byte makes the field malformed.
                let remaining = reader.remaining();
                if remaining + 1 > 255
                    || reader
                        .take(remaining)
                        .map_err(|_| VerifyError::PaymentTransaction)?
                        .iter()
                        .any(|byte| *byte != 0)
                {
                    return Err(VerifyError::PaymentTransaction);
                }
            }
            0x01 => {
                if primary.is_some() {
                    return Err(VerifyError::PaymentTransaction);
                }
                let key = reader
                    .array()
                    .map_err(|_| VerifyError::PaymentTransaction)?;
                decode_prime_point(key, false)?;
                primary = Some(key);
            }
            0x02 => {
                let length = bounded_count(
                    reader
                        .varint()
                        .map_err(|_| VerifyError::PaymentTransaction)?,
                    255,
                    true,
                )
                .map_err(|_| VerifyError::PaymentTransaction)?;
                reader
                    .take(length)
                    .map_err(|_| VerifyError::PaymentTransaction)?;
            }
            0x03 => {
                let length = bounded_count(
                    reader
                        .varint()
                        .map_err(|_| VerifyError::PaymentTransaction)?,
                    MAX_EXTRA_BYTES,
                    false,
                )
                .map_err(|_| VerifyError::PaymentTransaction)?;
                let field = reader
                    .take(length)
                    .map_err(|_| VerifyError::PaymentTransaction)?;
                let mut field_reader = Cursor::new(field);
                field_reader
                    .varint()
                    .map_err(|_| VerifyError::PaymentTransaction)?;
                field_reader
                    .take(32)
                    .map_err(|_| VerifyError::PaymentTransaction)?;
                field_reader
                    .finish()
                    .map_err(|_| VerifyError::PaymentTransaction)?;
            }
            0x04 => {
                if additional.is_some() {
                    return Err(VerifyError::PaymentTransaction);
                }
                let count = bounded_count(
                    reader
                        .varint()
                        .map_err(|_| VerifyError::PaymentTransaction)?,
                    MAX_OUTPUTS,
                    true,
                )
                .map_err(|_| VerifyError::PaymentTransaction)?;
                if count != output_count {
                    return Err(VerifyError::PaymentTransaction);
                }
                let mut keys = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = reader
                        .array()
                        .map_err(|_| VerifyError::PaymentTransaction)?;
                    decode_prime_point(key, false)?;
                    keys.push(key);
                }
                additional = Some(keys);
            }
            0xde => {
                let length = bounded_count(
                    reader
                        .varint()
                        .map_err(|_| VerifyError::PaymentTransaction)?,
                    MAX_EXTRA_BYTES,
                    true,
                )
                .map_err(|_| VerifyError::PaymentTransaction)?;
                reader
                    .take(length)
                    .map_err(|_| VerifyError::PaymentTransaction)?;
            }
            _ => return Err(VerifyError::PaymentTransaction),
        }
    }
    Ok(ExtraKeys {
        primary: primary.ok_or(VerifyError::PaymentProof)?,
        additional,
    })
}

pub(crate) fn verify_miner_transaction(blob: &[u8]) -> Result<([u8; 32], u64), VerifyError> {
    let mut reader = Cursor::new(blob);
    let prefix = parse_prefix(&mut reader, PrefixKind::Miner)?;
    if reader.varint().map_err(|_| VerifyError::MinerTransaction)? != 0 {
        return Err(VerifyError::MinerTransaction);
    }
    reader.finish().map_err(|_| VerifyError::MinerTransaction)?;

    let prefix_hash = keccak256(&blob[..prefix.prefix_length]);
    let null_base_hash = keccak256(&blob[prefix.prefix_length..]);
    let mut input = [0u8; 96];
    input[..32].copy_from_slice(&prefix_hash);
    input[32..64].copy_from_slice(&null_base_hash);
    // A null RingCT signature has no prunable part and uses the all-zero hash.
    let txid = keccak256(&input);
    Ok((
        txid,
        prefix
            .generator_height
            .ok_or(VerifyError::MinerTransaction)?,
    ))
}

pub(crate) fn parse_hashing_blob(blob: &[u8]) -> Result<HashingBlob, VerifyError> {
    let mut reader = Cursor::new(blob);
    let major = reader.varint().map_err(|_| VerifyError::BlockLink)?;
    if !(12..=16).contains(&major) {
        return Err(VerifyError::BlockLink);
    }
    let minor = reader.varint().map_err(|_| VerifyError::BlockLink)?;
    if minor > u8::MAX as u64 {
        return Err(VerifyError::BlockLink);
    }
    reader.varint().map_err(|_| VerifyError::BlockLink)?; // timestamp
    let previous = reader.array().map_err(|_| VerifyError::BlockLink)?;
    reader.take(4).map_err(|_| VerifyError::BlockLink)?; // little-endian nonce
    let transaction_root = reader.array().map_err(|_| VerifyError::BlockLink)?;
    let transaction_count = reader.varint().map_err(|_| VerifyError::BlockLink)?;
    if transaction_count == 0 {
        return Err(VerifyError::BlockLink);
    }
    reader.finish().map_err(|_| VerifyError::BlockLink)?;
    Ok(HashingBlob {
        previous,
        transaction_root,
        transaction_count,
    })
}

pub(crate) fn link_id(blob: &[u8]) -> [u8; 32] {
    let mut input = Vec::with_capacity(10 + blob.len());
    write_varint(blob.len() as u64, &mut input);
    input.extend_from_slice(blob);
    keccak256(&input)
}

fn canonical_scalar(bytes: [u8; 32]) -> Result<Scalar, VerifyError> {
    Option::<Scalar>::from(Scalar::from_canonical_bytes(bytes)).ok_or(VerifyError::PaymentProof)
}

fn hash_to_scalar(bytes: &[u8]) -> Scalar {
    Scalar::from_bytes_mod_order(keccak256(bytes))
}

fn decode_prime_point(bytes: [u8; 32], allow_identity: bool) -> Result<EdwardsPoint, VerifyError> {
    let point = CompressedEdwardsY(bytes)
        .decompress()
        .ok_or(VerifyError::PaymentProof)?;
    if point.compress().to_bytes() != bytes
        || !point.is_torsion_free()
        || (!allow_identity && point.is_identity())
    {
        return Err(VerifyError::PaymentProof);
    }
    Ok(point)
}

fn bounded_count(value: u64, maximum: usize, allow_zero: bool) -> Result<usize, ()> {
    let value = usize::try_from(value).map_err(|_| ())?;
    if value > maximum || (!allow_zero && value == 0) {
        return Err(());
    }
    Ok(value)
}

fn write_varint(mut value: u64, output: &mut Vec<u8>) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte);
        if value == 0 {
            break;
        }
    }
}

struct Cursor<'a> {
    bytes: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, position: 0 }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], ()> {
        let end = self.position.checked_add(length).ok_or(())?;
        let result = self.bytes.get(self.position..end).ok_or(())?;
        self.position = end;
        Ok(result)
    }

    fn byte(&mut self) -> Result<u8, ()> {
        Ok(self.take(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], ()> {
        self.take(N)?.try_into().map_err(|_| ())
    }

    fn varint(&mut self) -> Result<u64, ()> {
        let start = self.position;
        let mut value = 0u64;
        for index in 0..10 {
            let byte = self.byte()?;
            if index == 9 && byte > 1 {
                return Err(());
            }
            value |= ((byte & 0x7f) as u64) << (index * 7);
            if byte & 0x80 == 0 {
                let mut canonical = Vec::with_capacity(10);
                write_varint(value, &mut canonical);
                if self.bytes[start..self.position] != canonical {
                    return Err(());
                }
                return Ok(value);
            }
        }
        Err(())
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }

    fn is_finished(&self) -> bool {
        self.position == self.bytes.len()
    }

    fn finish(self) -> Result<(), ()> {
        if self.is_finished() {
            Ok(())
        } else {
            Err(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        decode_mainnet_address, keccak256, link_id, parse_hashing_blob, parse_prefix,
        parse_rct_base, pruned_transaction_id, verify_miner_transaction, Cursor, PrefixKind,
    };

    #[test]
    fn pinned_modern_payment_transaction_ids_match_official_fixtures() {
        // Extracted from the corresponding full transactions at pinned Monero
        // commit 25baaafa. Both expected IDs are recorded by upstream; this
        // covers the exact v2 prefix/base/prunable split for RingCT types 5/6.
        let fixtures = [
            (
                concat!(
                    "02000202000ba0f082059ba2830590e71dd2ed01e2c304a98112bb0fd3a901c621c018",
                    "fa02c7f3b79d28651f605f231eacd8b657af6644ed2d376a7e3961b79a190d0e8372",
                    "02000be9dbae0a84c6019cd006a4d605e262a7129722db02e506a235ba043d3e7cda5",
                    "b8e234c3ac93ffca8c60ace9e883bc3dcd7971192ecd9bbf776952e020002d82b1333",
                    "8cc2ec91bed8c305eda707eb8ca5912b5a1af3cf1bac5c7701cde40300028a689958",
                    "f12445eaefc79621145a147c76fa583cde29226066eeca00655354d92c01b75a5789",
                    "81187eb7e88f2bc89816f5900f791b9230f4ee17a248d977b22264a40209017a48c3",
                    "5f21bc3f46"
                ),
                concat!(
                    "05a0bf91d5010f435c7128f71c10c257ceb7dd9cb67d425a0ba7acdb49218789e1cf",
                    "68dd65d106ffac78ae558294ac630d0e0275d84c60c715ee2a8b151eb2c2a32aedbd",
                    "9dc77d3e304b5e68c230545dfcfeb22c3ca3"
                ),
                "0f8ffda0579ae73b5c9402284f995f2b59edd0df2369357b9cbe6a711713e759",
                "200c32150598edfea93b69e10b96eb873717bc10500c4c65e4b5cc8818b66d34",
            ),
            (
                concat!(
                    "02000102001096a48a1ab1b9bd01d0ddae029feb1b91de319cb11dddd21be6ea28f2b",
                    "107d661a0ab05abd104e294019653f709f48602af1f15c6fab3da19b3ef6ab0ceffe",
                    "7cd19b19cd741eb0d4a1b695b37d9fb6ac2020003700516ab3178942b319e2e4e798",
                    "5b3296b9393619905e37d616a819cca01e8b55200038d5b9072da48cbd466bd3519f",
                    "e92f92176f994dea73ac03762056ccae07806a5082c01ad7b21bd76c072b4d7af9a",
                    "e8425374f19ef9bf28f800faf36e5e3c3a587a73420209019946ee952c1eb4ba"
                ),
                concat!(
                    "0680b6b4f716920c12f293482b23ee59fdd89b1a75670149d07055f4f8fcdde1c12",
                    "896f8c0ee25c12fe389c3d4a4f40c6837163818c249b58fa1fc3331a732e502e043",
                    "e75a4106472192afcb4a6b7544dcc70e914182"
                ),
                "824cebe4ce6fb25648d92821c101eea74d81dc825a0d187d883698b712028b3f",
                "e89415b95564aa7e3587c91422756ba5303e727996e19c677630309a0d52a7ca",
            ),
        ];

        for (prefix_hex, base_hex, prunable_hex, expected_hex) in fixtures {
            let prefix_bytes = hex::decode(prefix_hex).unwrap();
            let base_bytes = hex::decode(base_hex).unwrap();
            let prunable_hash: [u8; 32] = hex::decode(prunable_hex).unwrap().try_into().unwrap();
            let mut prefix_reader = Cursor::new(&prefix_bytes);
            let prefix = parse_prefix(&mut prefix_reader, PrefixKind::Payment).unwrap();
            prefix_reader.finish().unwrap();
            parse_rct_base(&base_bytes, prefix.input_count, prefix.outputs.len(), 0).unwrap();
            assert_eq!(
                hex::encode(pruned_transaction_id(
                    &prefix_bytes,
                    &base_bytes,
                    prunable_hash
                )),
                expected_hex
            );
        }
    }

    #[test]
    fn keccak_empty_matches_monero() {
        assert_eq!(
            hex::encode(keccak256(&[])),
            "c5d2460186f7233c927e7db2dcc703c0e500b653ca82273b7bfad8045d85a470"
        );
    }

    #[test]
    fn canonical_varints_only() {
        assert_eq!(Cursor::new(&[0]).varint(), Ok(0));
        assert_eq!(Cursor::new(&[0x7f]).varint(), Ok(127));
        assert_eq!(Cursor::new(&[0x80, 0x01]).varint(), Ok(128));
        assert_eq!(
            Cursor::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]).varint(),
            Ok(u64::MAX)
        );
        assert!(Cursor::new(&[0x80, 0x00]).varint().is_err());
        assert!(Cursor::new(&[0x81, 0x00]).varint().is_err());
        assert!(Cursor::new(&[0x80]).varint().is_err());
        assert!(Cursor::new(&[0xff; 10]).varint().is_err());
        assert!(
            Cursor::new(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02,])
                .varint()
                .is_err()
        );
    }

    #[test]
    fn pinned_mainnet_hashing_blob_parses_and_has_exact_link_id() {
        // Monero mainnet block 3,727,300 from the adjacent library's pinned
        // official-daemon fixture. For modern blocks link_id is the block ID.
        let blob = hex::decode(concat!(
            "1010839e9fd306ddf0aaea2b6f4335030834756d5d4c40edd28a091d83ec03069a2d04",
            "6e77aa528a035600f81d4fc4a94dc933d3438d85087c30015792e4e159a6779080cc1",
            "25f559c92ef09"
        ))
        .unwrap();
        let parsed = parse_hashing_blob(&blob).unwrap();
        let expected_previous: [u8; 32] =
            hex::decode("ddf0aaea2b6f4335030834756d5d4c40edd28a091d83ec03069a2d046e77aa52")
                .unwrap()
                .try_into()
                .unwrap();
        assert_eq!(parsed.previous, expected_previous);
        assert_eq!(parsed.transaction_count, 9);
        assert_eq!(
            hex::encode(link_id(&blob)),
            "0bf187703bf5caf6b0e5c136db30645c8ad5ee991b68515027eda2d7308a363b"
        );
    }

    #[test]
    fn known_mainnet_standard_and_subaddress_decode() {
        let standard: &[u8; 95] = b"4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra";
        let subaddress: &[u8; 95] = b"8AW7SotwFrqfAKnibspuuhfowW4g3asvpQvdrTmPcpNr2GmXPtBBSxUPZQATAt8Vw2hiX9GDyxB4tMNgHjwt8qYsCeFDVvn";
        assert!(decode_mainnet_address(standard).is_ok());
        assert!(decode_mainnet_address(subaddress).is_ok());

        let mut corrupted = *standard;
        corrupted[94] = if corrupted[94] == b'1' { b'2' } else { b'1' };
        assert!(decode_mainnet_address(&corrupted).is_err());
    }

    #[test]
    fn pinned_monero_v2_coinbase_fixture_parses_and_hashes() {
        // Pinned Monero commit 25baaafa, tests/data/txs/
        // v2_coinbase_tx_7f88a52a.bin. The upstream fixture name carries the
        // first four bytes of its expected transaction hash.
        let blob = hex::decode(concat!(
            "02fc8db70101ffc08db7010180bde2a1c911031f214b304e74e9fe437ccd1f62b4777b204dea7a",
            "fdf844420dc5214971ef8d6cf334017543af4f79becc9e3d8701bfc6c405696a52d60332692703",
            "faad3475e0a8cfe402110000007147a4275600000000000000000000"
        ))
        .unwrap();
        let (txid, height) = verify_miner_transaction(&blob).unwrap();
        assert_eq!(height, 3_000_000);
        assert_eq!(&hex::encode(txid)[..8], "7f88a52a");
    }
}
