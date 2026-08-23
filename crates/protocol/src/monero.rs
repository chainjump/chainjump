use curve25519_dalek::{
    constants::ED25519_BASEPOINT_POINT,
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
    traits::IsIdentity,
};
use tiny_keccak::{Hasher, Keccak};

use crate::{KeySelector, OutProofV2, VerifyError, Witness};

const MAINNET_STANDARD_PREFIX: u8 = 18;
const MAINNET_SUBADDRESS_PREFIX: u8 = 42;
const RCT_TYPE_BULLETPROOF_PLUS: u64 = 6;
const H_BYTES: [u8; 32] = [
    0x8b, 0x65, 0x59, 0x70, 0x15, 0x37, 0x99, 0xaf, 0x2a, 0xea, 0xdc, 0x9f, 0xf1, 0xad, 0xd0, 0xea,
    0x6c, 0x72, 0x51, 0xd5, 0x41, 0x54, 0xcf, 0xa9, 0x2c, 0x17, 0x3a, 0x0d, 0xd3, 0x9c, 0x1f, 0x94,
];
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";
const HEX_ALPHABET: &[u8; 16] = b"0123456789abcdef";

/// A supported address kind.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum AddressKind {
    /// Mainnet standard address (network byte 18).
    Standard,
    /// Mainnet subaddress (network byte 42).
    Subaddress,
}

/// Fully decoded and curve-validated address material.
pub(crate) struct DecodedAddress {
    /// Address family used by the outgoing-proof equation.
    kind: AddressKind,
    /// Public spend key.
    spend: EdwardsPoint,
    /// Public view key.
    view: EdwardsPoint,
}

/// Compute Monero's `cn_fast_hash` (Keccak-256, not SHA3-256).
pub(crate) fn keccak256(input: &[u8]) -> [u8; 32] {
    let mut output = [0u8; 32];
    let mut hasher = Keccak::v256();
    hasher.update(input);
    hasher.finalize(&mut output);
    output
}

fn domain_hash(domain: &[u8], input: &[u8]) -> [u8; 32] {
    let mut output = [0u8; 32];
    let mut hasher = Keccak::v256();
    hasher.update(domain);
    hasher.update(input);
    hasher.finalize(&mut output);
    output
}

/// Decode exactly one 95-character mainnet standard address or subaddress.
pub(crate) fn decode_mainnet_address(address: &[u8; 95]) -> Result<DecodedAddress, VerifyError> {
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
    let spend = decode_nonidentity_prime_point(decoded[1..33].try_into().unwrap())
        .map_err(|_| VerifyError::Address)?;
    let view = decode_nonidentity_prime_point(decoded[33..65].try_into().unwrap())
        .map_err(|_| VerifyError::Address)?;
    Ok(DecodedAddress { kind, spend, view })
}

fn decode_base58_block(encoded: &[u8], output: &mut [u8]) -> Result<(), VerifyError> {
    let expected_encoded = match output.len() {
        5 => 7,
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
    if output.len() == 5 && value >= (1u64 << 40) {
        return Err(VerifyError::Address);
    }
    for byte in output.iter_mut().rev() {
        *byte = value as u8;
        value >>= 8;
    }

    Ok(())
}

struct Output {
    amount: u64,
    key: [u8; 32],
    view_tag: u8,
}

struct PaymentPrefix<'a> {
    output_count: usize,
    selected_output: Output,
    extra: &'a [u8],
}

struct ExtraKeys {
    primary: [u8; 32],
    selected_additional: Option<[u8; 32]>,
}

struct SelectedRct {
    encrypted_amount: [u8; 8],
    commitment: [u8; 32],
}

/// The authenticated fields extracted from one canonical hashing blob.
pub(crate) struct HashingBlob {
    pub(crate) previous: [u8; 32],
    pub(crate) transaction_root: [u8; 32],
    pub(crate) transaction_count: u64,
}

pub(crate) fn verify_payment(
    witness: &Witness,
    address: &DecodedAddress,
) -> Result<[u8; 32], VerifyError> {
    let statement = &witness.statement;
    let output_index =
        usize::try_from(witness.output_index).map_err(|_| VerifyError::PaymentTransaction)?;
    let prefix = parse_payment_prefix(&witness.payment_prefix, output_index)?;
    let selected_rct = parse_rct_base(&witness.rct_base, prefix.output_count, output_index)?;

    let txid = pruned_transaction_id(
        &witness.payment_prefix,
        &witness.rct_base,
        witness.prunable_hash,
    );

    let keys = parse_extra_keys(prefix.extra, prefix.output_count, output_index)?;
    let selected_tx_key = match witness.key_selector {
        KeySelector::Primary => keys.primary,
        KeySelector::Additional => keys.selected_additional.ok_or(VerifyError::PaymentProof)?,
    };
    let tx_key = decode_nonidentity_prime_point(selected_tx_key)?;
    let shared = decode_nonidentity_prime_point(witness.out_proof.shared_secret)?;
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
    write_varint(witness.output_index, &mut derivation_input);
    let shared_scalar = hash_to_scalar(&derivation_input);
    let expected_output = address.spend + ED25519_BASEPOINT_POINT * shared_scalar;
    let selected_output = &prefix.selected_output;
    if selected_output.amount != 0 || expected_output.compress().to_bytes() != selected_output.key {
        return Err(VerifyError::PaymentProof);
    }
    if domain_hash(b"view_tag", &derivation_input)[0] != selected_output.view_tag {
        return Err(VerifyError::PaymentProof);
    }

    let shared_scalar_bytes = shared_scalar.to_bytes();
    let amount_mask = domain_hash(b"amount", &shared_scalar_bytes);
    let mut amount_bytes = selected_rct.encrypted_amount;
    for (byte, mask) in amount_bytes.iter_mut().zip(amount_mask) {
        *byte ^= mask;
    }
    let amount = u64::from_le_bytes(amount_bytes);
    if amount < statement.winning_xmr_amount {
        return Err(VerifyError::PaymentProof);
    }

    let mask = Scalar::from_bytes_mod_order(domain_hash(b"commitment_mask", &shared_scalar_bytes));
    let h = decode_prime_point(H_BYTES)?;
    let expected_commitment = ED25519_BASEPOINT_POINT * mask + h * Scalar::from(amount);
    let actual_commitment = decode_prime_point(selected_rct.commitment)?;
    if expected_commitment != actual_commitment {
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
        message.push(HEX_ALPHABET[usize::from(byte >> 4)]);
        message.push(HEX_ALPHABET[usize::from(byte & 0x0f)]);
    }
    let message_hash = keccak256(&message);
    let separator = keccak256(b"TXPROOF_V2");

    let spend = match address.kind {
        AddressKind::Standard => [0u8; 32],
        AddressKind::Subaddress => address.spend.compress().to_bytes(),
    };
    let challenge = [
        message_hash,
        proof.shared_secret,
        x.compress().to_bytes(),
        y.compress().to_bytes(),
        separator,
        tx_key.compress().to_bytes(),
        address.view.compress().to_bytes(),
        spend,
    ];
    if hash_to_scalar(challenge.as_flattened()) != c {
        return Err(VerifyError::PaymentProof);
    }
    Ok(())
}

fn parse_rct_base(
    blob: &[u8],
    output_count: usize,
    selected: usize,
) -> Result<SelectedRct, VerifyError> {
    let mut reader = Cursor::new(blob, VerifyError::PaymentTransaction);
    let rct_type = reader.varint()?;
    if rct_type != RCT_TYPE_BULLETPROOF_PLUS {
        return Err(VerifyError::PaymentTransaction);
    }
    // Transaction fee.
    reader.varint()?;

    let mut encrypted_amount = [0u8; 8];
    for index in 0..output_count {
        let amount: [u8; 8] = reader.array()?;
        if index == selected {
            encrypted_amount = amount;
        }
    }
    let mut commitment = [0u8; 32];
    for index in 0..output_count {
        let candidate: [u8; 32] = reader.array()?;
        if index == selected {
            commitment = candidate;
        }
    }
    reader.finish()?;
    Ok(SelectedRct {
        encrypted_amount,
        commitment,
    })
}

fn parse_payment_prefix(blob: &[u8], selected: usize) -> Result<PaymentPrefix<'_>, VerifyError> {
    let mut reader = Cursor::new(blob, VerifyError::PaymentTransaction);
    let error = reader.error;
    if reader.varint()? != 2 {
        return Err(error);
    }
    if reader.varint()? != 0 {
        return Err(error);
    }

    let input_count = reader.nonzero_count()?;
    for _ in 0..input_count {
        if reader.byte()? != 0x02 {
            return Err(error);
        }
        reader.varint()?; // clear amount
        if reader.varint()? != 16 {
            return Err(error);
        }
        for _ in 0..16 {
            reader.varint()?;
        }
        reader.take(32)?; // key image
    }

    let output_count = reader.nonzero_count()?;
    if selected >= output_count {
        return Err(error);
    }
    let mut selected_output = None;
    for index in 0..output_count {
        let output = parse_output(&mut reader)?;
        if index == selected {
            selected_output = Some(output);
        }
    }
    let extra_length = reader.count()?;
    let extra = reader.take(extra_length)?;
    reader.finish()?;
    Ok(PaymentPrefix {
        output_count,
        selected_output: selected_output.ok_or(error)?,
        extra,
    })
}

fn parse_output(reader: &mut Cursor<'_>) -> Result<Output, VerifyError> {
    let amount = reader.varint()?;
    if reader.byte()? != 0x03 {
        return Err(reader.error);
    }
    Ok(Output {
        amount,
        key: reader.array()?,
        view_tag: reader.byte()?,
    })
}

fn parse_extra_keys(
    extra: &[u8],
    output_count: usize,
    selected: usize,
) -> Result<ExtraKeys, VerifyError> {
    let mut reader = Cursor::new(extra, VerifyError::PaymentTransaction);
    let mut primary = None;
    let mut selected_additional = None;
    let mut saw_additional = false;
    while !reader.is_finished() {
        match reader.byte()? {
            0x00 => {
                // Monero padding consumes the remainder and is capped at 255
                // bytes. A following nonzero byte makes the field malformed.
                let remaining = reader.remaining();
                if remaining.checked_add(1).is_none_or(|length| length > 255)
                    || reader.take(remaining)?.iter().any(|byte| *byte != 0)
                {
                    return Err(VerifyError::PaymentTransaction);
                }
            }
            0x01 => {
                if primary.is_some() {
                    return Err(VerifyError::PaymentTransaction);
                }
                let key = reader.array()?;
                decode_nonidentity_prime_point(key)?;
                primary = Some(key);
            }
            0x02 => {
                let length = reader.bounded_count(255)?;
                reader.take(length)?;
            }
            0x03 => {
                let length = reader.nonzero_count()?;
                let field = reader.take(length)?;
                let mut field_reader = Cursor::new(field, VerifyError::PaymentTransaction);
                field_reader.varint()?;
                field_reader.take(32)?;
                field_reader.finish()?;
            }
            0x04 => {
                if saw_additional {
                    return Err(VerifyError::PaymentTransaction);
                }
                saw_additional = true;
                let count = reader.count()?;
                if count != output_count {
                    return Err(VerifyError::PaymentTransaction);
                }
                for index in 0..count {
                    let key = reader.array()?;
                    decode_nonidentity_prime_point(key)?;
                    if index == selected {
                        selected_additional = Some(key);
                    }
                }
            }
            0xde => {
                let length = reader.count()?;
                reader.take(length)?;
            }
            _ => return Err(VerifyError::PaymentTransaction),
        }
    }
    Ok(ExtraKeys {
        primary: primary.ok_or(VerifyError::PaymentProof)?,
        selected_additional,
    })
}

pub(crate) fn verify_miner_transaction(blob: &[u8]) -> Result<([u8; 32], u64), VerifyError> {
    let mut reader = Cursor::new(blob, VerifyError::MinerTransaction);
    if reader.varint()? != 2 {
        return Err(VerifyError::MinerTransaction);
    }
    reader.varint()?; // unlock time
    if reader.varint()? != 1 || reader.byte()? != 0xff {
        return Err(VerifyError::MinerTransaction);
    }
    let height = reader.varint()?;
    let output_count = reader.nonzero_count()?;
    for _ in 0..output_count {
        parse_output(&mut reader)?;
    }
    let extra_length = reader.count()?;
    reader.take(extra_length)?;
    let prefix_length = reader.position;
    if reader.varint()? != 0 {
        return Err(VerifyError::MinerTransaction);
    }
    reader.finish()?;

    let prefix_hash = keccak256(&blob[..prefix_length]);
    let null_base_hash = keccak256(&blob[prefix_length..]);
    let mut input = [0u8; 96];
    input[..32].copy_from_slice(&prefix_hash);
    input[32..64].copy_from_slice(&null_base_hash);
    // A null RingCT signature has no prunable part and uses the all-zero hash.
    let txid = keccak256(&input);
    Ok((txid, height))
}

pub(crate) fn parse_hashing_blob(blob: &[u8]) -> Result<HashingBlob, VerifyError> {
    let mut reader = Cursor::new(blob, VerifyError::BlockLink);
    if reader.varint()? != 16 {
        return Err(VerifyError::BlockLink);
    }
    let minor = reader.varint()?;
    if minor > u64::from(u8::MAX) {
        return Err(VerifyError::BlockLink);
    }
    reader.varint()?; // timestamp
    let previous = reader.array()?;
    reader.take(4)?; // little-endian nonce
    let transaction_root = reader.array()?;
    let transaction_count = reader.varint()?;
    if transaction_count == 0 {
        return Err(VerifyError::BlockLink);
    }
    reader.finish()?;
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

fn decode_prime_point(bytes: [u8; 32]) -> Result<EdwardsPoint, VerifyError> {
    let point = CompressedEdwardsY(bytes)
        .decompress()
        .ok_or(VerifyError::PaymentProof)?;
    if point.compress().to_bytes() != bytes || !point.is_torsion_free() {
        return Err(VerifyError::PaymentProof);
    }
    Ok(point)
}

fn decode_nonidentity_prime_point(bytes: [u8; 32]) -> Result<EdwardsPoint, VerifyError> {
    let point = decode_prime_point(bytes)?;
    if point.is_identity() {
        return Err(VerifyError::PaymentProof);
    }
    Ok(point)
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
    error: VerifyError,
}

impl<'a> Cursor<'a> {
    fn new(bytes: &'a [u8], error: VerifyError) -> Self {
        Self {
            bytes,
            position: 0,
            error,
        }
    }

    fn take(&mut self, length: usize) -> Result<&'a [u8], VerifyError> {
        let end = self.position.checked_add(length).ok_or(self.error)?;
        let result = self.bytes.get(self.position..end).ok_or(self.error)?;
        self.position = end;
        Ok(result)
    }

    fn byte(&mut self) -> Result<u8, VerifyError> {
        Ok(self.take(1)?[0])
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], VerifyError> {
        self.take(N)?.try_into().map_err(|_| self.error)
    }

    fn varint(&mut self) -> Result<u64, VerifyError> {
        let mut value = 0u64;
        for index in 0..10 {
            let byte = self.byte()?;
            if index == 9 && byte > 1 {
                return Err(self.error);
            }
            value |= u64::from(byte & 0x7f) << (index * 7);
            if byte & 0x80 == 0 {
                // A multibyte unsigned varint whose final group is zero has
                // an equivalent shorter encoding.
                if index != 0 && byte == 0 {
                    return Err(self.error);
                }
                return Ok(value);
            }
        }
        Err(self.error)
    }

    fn count(&mut self) -> Result<usize, VerifyError> {
        usize::try_from(self.varint()?).map_err(|_| self.error)
    }

    fn bounded_count(&mut self, maximum: usize) -> Result<usize, VerifyError> {
        let value = self.count()?;
        if value > maximum {
            return Err(self.error);
        }
        Ok(value)
    }

    fn nonzero_count(&mut self) -> Result<usize, VerifyError> {
        let value = self.count()?;
        if value == 0 {
            return Err(self.error);
        }
        Ok(value)
    }

    fn remaining(&self) -> usize {
        self.bytes.len() - self.position
    }

    fn is_finished(&self) -> bool {
        self.position == self.bytes.len()
    }

    fn finish(self) -> Result<(), VerifyError> {
        if self.is_finished() {
            Ok(())
        } else {
            Err(self.error)
        }
    }
}

#[cfg(test)]
#[path = "monero_vectors.rs"]
mod vectors;

#[cfg(test)]
mod tests {
    use super::{
        decode_mainnet_address, keccak256, link_id, parse_extra_keys, parse_hashing_blob,
        parse_payment_prefix, pruned_transaction_id, verify_miner_transaction, Cursor,
    };
    use crate::VerifyError;
    use curve25519_dalek::constants::ED25519_BASEPOINT_POINT;

    fn cursor(bytes: &[u8]) -> Cursor<'_> {
        Cursor::new(bytes, VerifyError::PaymentTransaction)
    }

    fn append_varint(output: &mut Vec<u8>, mut value: u64) {
        loop {
            let mut byte = (value & 0x7f) as u8;
            value >>= 7;
            if value != 0 {
                byte |= 0x80;
            }
            output.push(byte);
            if value == 0 {
                return;
            }
        }
    }

    fn append_current_input(output: &mut Vec<u8>) {
        output.push(0x02);
        output.push(0);
        output.push(16);
        output.extend_from_slice(&[1; 16]);
        output.extend_from_slice(&[0x55; 32]);
    }

    #[test]
    fn pinned_current_pruned_transaction_id_matches_official_fixture() {
        // Extracted from the corresponding full type-6 transaction at pinned
        // Monero commit 25baaafa. The expected ID is recorded by upstream.
        let prefix = hex::decode(concat!(
            "02000102001096a48a1ab1b9bd01d0ddae029feb1b91de319cb11dddd21be6ea28f2b",
            "107d661a0ab05abd104e294019653f709f48602af1f15c6fab3da19b3ef6ab0ceffe",
            "7cd19b19cd741eb0d4a1b695b37d9fb6ac2020003700516ab3178942b319e2e4e798",
            "5b3296b9393619905e37d616a819cca01e8b55200038d5b9072da48cbd466bd3519f",
            "e92f92176f994dea73ac03762056ccae07806a5082c01ad7b21bd76c072b4d7af9a",
            "e8425374f19ef9bf28f800faf36e5e3c3a587a73420209019946ee952c1eb4ba"
        ))
        .unwrap();
        let base = hex::decode(concat!(
            "0680b6b4f716920c12f293482b23ee59fdd89b1a75670149d07055f4f8fcdde1c12",
            "896f8c0ee25c12fe389c3d4a4f40c6837163818c249b58fa1fc3331a732e502e043",
            "e75a4106472192afcb4a6b7544dcc70e914182"
        ))
        .unwrap();
        let prunable_hash =
            hex::decode("824cebe4ce6fb25648d92821c101eea74d81dc825a0d187d883698b712028b3f")
                .unwrap()
                .try_into()
                .unwrap();
        assert_eq!(
            hex::encode(pruned_transaction_id(&prefix, &base, prunable_hash)),
            "e89415b95564aa7e3587c91422756ba5303e727996e19c677630309a0d52a7ca"
        );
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
        assert_eq!(cursor(&[0]).varint(), Ok(0));
        assert_eq!(cursor(&[0x7f]).varint(), Ok(127));
        assert_eq!(cursor(&[0x80, 0x01]).varint(), Ok(128));
        assert_eq!(
            cursor(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x01]).varint(),
            Ok(u64::MAX)
        );
        assert!(cursor(&[0x80, 0x00]).varint().is_err());
        assert!(cursor(&[0x81, 0x00]).varint().is_err());
        assert!(cursor(&[0x80]).varint().is_err());
        assert!(cursor(&[0xff; 10]).varint().is_err());
        assert!(
            cursor(&[0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x02,])
                .varint()
                .is_err()
        );
    }

    #[test]
    fn payment_parser_accepts_counts_and_extra_beyond_removed_caps() {
        let mut many_inputs = vec![2, 0];
        append_varint(&mut many_inputs, 16_385);
        for _ in 0..16_385 {
            append_current_input(&mut many_inputs);
        }
        many_inputs.push(1);
        many_inputs.extend_from_slice(&[0, 0x03]);
        many_inputs.extend_from_slice(&[0x22; 32]);
        many_inputs.extend_from_slice(&[0, 0]);
        assert!(parse_payment_prefix(&many_inputs, 0).is_ok());

        let mut many_outputs = vec![2, 0, 1];
        append_current_input(&mut many_outputs);
        append_varint(&mut many_outputs, 16_385);
        for _ in 0..16_385 {
            many_outputs.extend_from_slice(&[0, 0x03]);
            many_outputs.extend_from_slice(&[0x22; 32]);
            many_outputs.push(0);
        }
        many_outputs.push(0);
        assert!(parse_payment_prefix(&many_outputs, 16_384).is_ok());

        let mut extra = vec![0x01];
        extra.extend_from_slice(&ED25519_BASEPOINT_POINT.compress().to_bytes());
        extra.push(0xde);
        append_varint(&mut extra, 65_537);
        extra.resize(extra.len() + 65_537, 0);
        assert!(parse_extra_keys(&extra, 1, 0).is_ok());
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
        // v2_coinbase_tx_7f88a52a.bin. The name carries the first four bytes;
        // the full value below is from upstream `get_transaction_hash`.
        let blob = hex::decode(concat!(
            "02fc8db70101ffc08db7010180bde2a1c911031f214b304e74e9fe437ccd1f62b4777b204dea7a",
            "fdf844420dc5214971ef8d6cf334017543af4f79becc9e3d8701bfc6c405696a52d60332692703",
            "faad3475e0a8cfe402110000007147a4275600000000000000000000"
        ))
        .unwrap();
        let (txid, height) = verify_miner_transaction(&blob).unwrap();
        assert_eq!(height, 3_000_000);
        assert_eq!(
            hex::encode(txid),
            "7f88a52afdab303ddb9d444cb5b53adb5a12c63a82e898a9d2db9f76dd1127f6"
        );
    }
}
