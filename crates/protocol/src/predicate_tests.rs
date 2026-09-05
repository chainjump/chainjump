use curve25519_dalek::{
    constants::ED25519_BASEPOINT_POINT,
    edwards::{CompressedEdwardsY, EdwardsPoint},
    scalar::Scalar,
};

use crate::{
    keccak256,
    monero::{link_id, verify_miner_transaction},
    verify_with_hasher, AddressKind, KeySelector, OutProofV2, PublicValues, Statement, VerifyError,
    Witness, MAX_BLOCK_LINKS, MAX_WITNESS_BYTES,
};

const H_BYTES: [u8; 32] = [
    0x8b, 0x65, 0x59, 0x70, 0x15, 0x37, 0x99, 0xaf, 0x2a, 0xea, 0xdc, 0x9f, 0xf1, 0xad, 0xd0, 0xea,
    0x6c, 0x72, 0x51, 0xd5, 0x41, 0x54, 0xcf, 0xa9, 0x2c, 0x17, 0x3a, 0x0d, 0xd3, 0x9c, 0x1f, 0x94,
];
const BASE58_ALPHABET: &[u8; 58] = b"123456789ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz";

#[derive(Clone)]
struct Config {
    kind: AddressKind,
    selector: KeySelector,
    link_count: usize,
    winning_amount: u64,
    payment_amount: u64,
    payment_height: u64,
    minimum_height: u64,
    randomx_difficulty: u128,
    unlock_time: u64,
    include_additional: bool,
    duplicate_primary: bool,
    duplicate_additional: bool,
    corrupt_output_key: bool,
    corrupt_view_tag: bool,
    nonzero_clear_amount: bool,
    trailing_prefix_byte: bool,
    trailing_rct_byte: bool,
    miner_output_count: usize,
    miner_extra_bytes: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            kind: AddressKind::Standard,
            selector: KeySelector::Primary,
            link_count: 0,
            winning_amount: 4_200_000_000,
            payment_amount: 4_200_000_001,
            payment_height: 3_123_456,
            minimum_height: 3_123_456,
            randomx_difficulty: 17,
            unlock_time: 0,
            include_additional: true,
            duplicate_primary: false,
            duplicate_additional: false,
            corrupt_output_key: false,
            corrupt_view_tag: false,
            nonzero_clear_amount: false,
            trailing_prefix_byte: false,
            trailing_rct_byte: false,
            miner_output_count: 1,
            miner_extra_bytes: 33,
        }
    }
}

struct Fixture {
    witness: Witness,
    txid: [u8; 32],
    output_key: [u8; 32],
    work_blob: Vec<u8>,
    other_valid_address: [u8; 95],
}

fn scalar(value: u64) -> Scalar {
    Scalar::from(value)
}

fn hash_to_scalar(input: &[u8]) -> Scalar {
    Scalar::from_bytes_mod_order(keccak256(input))
}

fn varint(mut value: u64) -> Vec<u8> {
    let mut output = Vec::new();
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        output.push(byte);
        if value == 0 {
            return output;
        }
    }
}

fn point(secret: Scalar) -> EdwardsPoint {
    ED25519_BASEPOINT_POINT * secret
}

fn address_material(kind: AddressKind, offset: u64) -> (EdwardsPoint, EdwardsPoint, [u8; 95]) {
    let spend = point(scalar(5 + offset));
    let view = match kind {
        AddressKind::Standard => point(scalar(7 + offset)),
        AddressKind::Subaddress => spend * scalar(7 + offset),
    };
    let prefix = match kind {
        AddressKind::Standard => 18,
        AddressKind::Subaddress => 42,
    };
    let mut decoded = Vec::with_capacity(69);
    decoded.push(prefix);
    decoded.extend_from_slice(&spend.compress().to_bytes());
    decoded.extend_from_slice(&view.compress().to_bytes());
    decoded.extend_from_slice(&keccak256(&decoded)[..4]);
    (spend, view, encode_address(&decoded))
}

fn encode_address(decoded: &[u8]) -> [u8; 95] {
    assert_eq!(decoded.len(), 69);
    let mut output = Vec::with_capacity(95);
    for block in decoded[..64].chunks_exact(8) {
        encode_base58_block(block, 11, &mut output);
    }
    encode_base58_block(&decoded[64..], 7, &mut output);
    output.try_into().unwrap()
}

fn encode_base58_block(bytes: &[u8], encoded_size: usize, output: &mut Vec<u8>) {
    let mut value = bytes
        .iter()
        .fold(0u64, |current, byte| (current << 8) | (*byte as u64));
    let start = output.len();
    output.resize(start + encoded_size, BASE58_ALPHABET[0]);
    for index in (start..start + encoded_size).rev() {
        output[index] = BASE58_ALPHABET[(value % 58) as usize];
        value /= 58;
    }
    assert_eq!(value, 0);
}

fn tx_public_key(kind: AddressKind, secret: Scalar, spend: EdwardsPoint) -> EdwardsPoint {
    match kind {
        AddressKind::Standard => point(secret),
        AddressKind::Subaddress => spend * secret,
    }
}

fn shared_secret(secret: Scalar, view: EdwardsPoint) -> EdwardsPoint {
    view * secret
}

fn derivation_scalar(shared: EdwardsPoint, output_index: u64) -> (Scalar, Vec<u8>) {
    let mut input = shared.mul_by_cofactor().compress().to_bytes().to_vec();
    input.extend_from_slice(&varint(output_index));
    (hash_to_scalar(&input), input)
}

fn output_material(
    spend: EdwardsPoint,
    shared: EdwardsPoint,
    output_index: u64,
    amount: u64,
) -> ([u8; 32], u8, [u8; 8], [u8; 32]) {
    let (amount_key, derivation_input) = derivation_scalar(shared, output_index);
    let output_key = (spend + point(amount_key)).compress().to_bytes();

    let mut tag_input = b"view_tag".to_vec();
    tag_input.extend_from_slice(&derivation_input);
    let view_tag = keccak256(&tag_input)[0];

    let mut amount_input = b"amount".to_vec();
    amount_input.extend_from_slice(&amount_key.to_bytes());
    let amount_mask = keccak256(&amount_input);
    let mut encrypted_amount = amount.to_le_bytes();
    for (byte, mask) in encrypted_amount.iter_mut().zip(amount_mask) {
        *byte ^= mask;
    }

    let mut commitment_input = b"commitment_mask".to_vec();
    commitment_input.extend_from_slice(&amount_key.to_bytes());
    let mask = hash_to_scalar(&commitment_input);
    let h = CompressedEdwardsY(H_BYTES).decompress().unwrap();
    let commitment = (point(mask) + h * Scalar::from(amount))
        .compress()
        .to_bytes();
    (output_key, view_tag, encrypted_amount, commitment)
}

fn txid(prefix: &[u8], base: &[u8], prunable_hash: [u8; 32]) -> [u8; 32] {
    let mut hashes = [0u8; 96];
    hashes[..32].copy_from_slice(&keccak256(prefix));
    hashes[32..64].copy_from_slice(&keccak256(base));
    hashes[64..].copy_from_slice(&prunable_hash);
    keccak256(&hashes)
}

fn make_out_proof(
    swap_id: [u8; 32],
    txid: [u8; 32],
    kind: AddressKind,
    spend: EdwardsPoint,
    view: EdwardsPoint,
    tx_secret: Scalar,
) -> OutProofV2 {
    let tx_key = tx_public_key(kind, tx_secret, spend);
    let shared = shared_secret(tx_secret, view);
    let nonce = scalar(101);
    let proof_base = match kind {
        AddressKind::Standard => ED25519_BASEPOINT_POINT,
        AddressKind::Subaddress => spend,
    };
    let x = proof_base * nonce;
    let y = view * nonce;

    let mut message = Vec::with_capacity(111);
    message.extend_from_slice(&txid);
    message.extend_from_slice(b"ETH-XMR-SWAP/1:");
    for byte in swap_id {
        message.push(b"0123456789abcdef"[(byte >> 4) as usize]);
        message.push(b"0123456789abcdef"[(byte & 0x0f) as usize]);
    }
    let mut challenge = Vec::with_capacity(256);
    challenge.extend_from_slice(&keccak256(&message));
    challenge.extend_from_slice(&shared.compress().to_bytes());
    challenge.extend_from_slice(&x.compress().to_bytes());
    challenge.extend_from_slice(&y.compress().to_bytes());
    challenge.extend_from_slice(&keccak256(b"TXPROOF_V2"));
    challenge.extend_from_slice(&tx_key.compress().to_bytes());
    challenge.extend_from_slice(&view.compress().to_bytes());
    match kind {
        AddressKind::Standard => challenge.extend_from_slice(&[0u8; 32]),
        AddressKind::Subaddress => challenge.extend_from_slice(&spend.compress().to_bytes()),
    }
    let c = hash_to_scalar(&challenge);
    let r = nonce - c * tx_secret;
    OutProofV2 {
        shared_secret: shared.compress().to_bytes(),
        c: c.to_bytes(),
        r: r.to_bytes(),
    }
}

fn payment_prefix(
    config: &Config,
    output_key: [u8; 32],
    view_tag: u8,
    primary_key: [u8; 32],
    additional_keys: &[[u8; 32]],
) -> Vec<u8> {
    let output_count = additional_keys.len();
    let mut prefix = Vec::new();
    prefix.extend_from_slice(&varint(2));
    prefix.extend_from_slice(&varint(config.unlock_time));
    prefix.extend_from_slice(&varint(1));
    prefix.push(0x02);
    prefix.extend_from_slice(&varint(0));
    prefix.extend_from_slice(&varint(16));
    for offset in 1..=16 {
        prefix.extend_from_slice(&varint(offset));
    }
    prefix.extend_from_slice(&[0x55; 32]);
    prefix.extend_from_slice(&varint(output_count as u64));
    for index in 0..output_count {
        prefix.extend_from_slice(&varint(0));
        if index == 1 {
            prefix.push(0x03);
            prefix.extend_from_slice(&output_key);
            prefix.push(view_tag);
        } else {
            prefix.push(0x03);
            prefix.extend_from_slice(&point(scalar(150 + index as u64)).compress().to_bytes());
            prefix.push(index as u8);
        }
    }
    let mut extra = Vec::new();
    extra.push(0x01);
    extra.extend_from_slice(&primary_key);
    if config.duplicate_primary {
        extra.push(0x01);
        extra.extend_from_slice(&primary_key);
    }
    if config.include_additional {
        extra.push(0x04);
        extra.extend_from_slice(&varint(additional_keys.len() as u64));
        for key in additional_keys {
            extra.extend_from_slice(key);
        }
        if config.duplicate_additional {
            extra.push(0x04);
            extra.extend_from_slice(&varint(additional_keys.len() as u64));
            for key in additional_keys {
                extra.extend_from_slice(key);
            }
        }
    }
    prefix.extend_from_slice(&varint(extra.len() as u64));
    prefix.extend_from_slice(&extra);
    prefix
}

fn rct_base(
    output_count: usize,
    selected_amount: [u8; 8],
    selected_commitment: [u8; 32],
) -> Vec<u8> {
    let mut base = vec![6, 0];
    for index in 0..output_count {
        base.extend_from_slice(if index == 1 {
            &selected_amount
        } else {
            &[0u8; 8]
        });
    }
    for index in 0..output_count {
        if index == 1 {
            base.extend_from_slice(&selected_commitment);
        } else {
            base.extend_from_slice(&point(scalar(200 + index as u64)).compress().to_bytes());
        }
    }
    base
}

fn miner_transaction(height: u64, output_count: usize, extra_bytes: usize) -> Vec<u8> {
    assert!(output_count > 0);
    let mut prefix = Vec::new();
    prefix.extend_from_slice(&varint(2));
    prefix.extend_from_slice(&varint(height + 60));
    prefix.extend_from_slice(&varint(1));
    prefix.push(0xff);
    prefix.extend_from_slice(&varint(height));
    prefix.extend_from_slice(&varint(output_count as u64));
    let output_key = point(scalar(301)).compress().to_bytes();
    for index in 0..output_count {
        prefix.extend_from_slice(&varint(if index == 0 { 600_000_000_000 } else { 0 }));
        prefix.push(0x03);
        prefix.extend_from_slice(&output_key);
        prefix.push(0x42);
    }
    let mut extra = vec![0; extra_bytes];
    if extra_bytes >= 33 {
        extra[0] = 0x01;
        extra[1..33].copy_from_slice(&point(scalar(302)).compress().to_bytes());
    }
    prefix.extend_from_slice(&varint(extra.len() as u64));
    prefix.extend_from_slice(&extra);
    prefix.push(0);
    prefix
}

fn hash_pair(left: [u8; 32], right: [u8; 32]) -> [u8; 32] {
    let mut input = [0u8; 64];
    input[..32].copy_from_slice(&left);
    input[32..].copy_from_slice(&right);
    keccak256(&input)
}

fn hashing_blob(previous: [u8; 32], root: [u8; 32], count: u64, nonce: u32) -> Vec<u8> {
    let mut blob = Vec::new();
    blob.extend_from_slice(&varint(16));
    blob.extend_from_slice(&varint(16));
    blob.extend_from_slice(&varint(1_700_000_000 + nonce as u64));
    blob.extend_from_slice(&previous);
    blob.extend_from_slice(&nonce.to_le_bytes());
    blob.extend_from_slice(&root);
    blob.extend_from_slice(&varint(count));
    blob
}

fn fixture(config: Config) -> Fixture {
    assert!(config.link_count <= MAX_BLOCK_LINKS);
    let (spend, view, address) = address_material(config.kind, 0);
    let (_, _, other_valid_address) = address_material(config.kind, 50);
    let primary_secret = scalar(13);
    let additional_secrets = [scalar(21), scalar(22), scalar(23)];
    let primary_key = tx_public_key(config.kind, primary_secret, spend)
        .compress()
        .to_bytes();
    let additional_keys: Vec<[u8; 32]> = additional_secrets
        .iter()
        .map(|secret| {
            tx_public_key(config.kind, *secret, spend)
                .compress()
                .to_bytes()
        })
        .collect();
    let selected_secret = match config.selector {
        KeySelector::Primary => primary_secret,
        KeySelector::Additional => additional_secrets[1],
    };
    let shared = shared_secret(selected_secret, view);
    let (mut output_key, mut view_tag, encrypted_amount, commitment) =
        output_material(spend, shared, 1, config.payment_amount);
    if config.corrupt_output_key {
        output_key[0] ^= 1;
    }
    if config.corrupt_view_tag {
        view_tag ^= 1;
    }
    let mut payment_prefix =
        payment_prefix(&config, output_key, view_tag, primary_key, &additional_keys);
    if config.nonzero_clear_amount {
        // Version-2 RingCT output amounts must be zero in the prefix. The
        // selected output is the second of three outputs in this fixture.
        let first_output = payment_prefix
            .windows(32)
            .position(|window| window == output_key)
            .unwrap();
        payment_prefix[first_output - 2] = 1;
    }
    if config.trailing_prefix_byte {
        payment_prefix.push(0);
    }
    let mut rct_base = rct_base(additional_keys.len(), encrypted_amount, commitment);
    if config.trailing_rct_byte {
        rct_base.push(0);
    }
    let prunable_hash = [0xa5; 32];
    let payment_txid = txid(&payment_prefix, &rct_base, prunable_hash);
    let statement = Statement {
        swap_id: [0x11; 32],
        recipient_address: address,
        winning_xmr_amount: config.winning_amount,
        min_payment_height: config.minimum_height,
        randomx_difficulty: config.randomx_difficulty,
    };
    let out_proof = make_out_proof(
        statement.swap_id,
        payment_txid,
        config.kind,
        spend,
        view,
        selected_secret,
    );

    let miner_transaction = miner_transaction(
        config.payment_height,
        config.miner_output_count,
        config.miner_extra_bytes,
    );
    let (miner_txid, parsed_height) = verify_miner_transaction(&miner_transaction).unwrap();
    assert_eq!(parsed_height, config.payment_height);
    let other_txid = [0x99; 32];
    let payment_pair = hash_pair(payment_txid, other_txid);
    let root = hash_pair(miner_txid, payment_pair);
    let mut linked_blocks = vec![hashing_blob([0x44; 32], root, 3, 1)];
    for index in 0..config.link_count {
        let previous = link_id(linked_blocks.last().unwrap());
        linked_blocks.push(hashing_blob(
            previous,
            [index as u8; 32],
            1,
            index as u32 + 2,
        ));
    }
    let work_blob = linked_blocks.last().unwrap().clone();
    let witness = Witness {
        statement,
        payment_prefix,
        rct_base,
        prunable_hash,
        output_index: 1,
        key_selector: config.selector,
        out_proof,
        miner_transaction,
        payment_transaction_index: 1,
        miner_path: vec![payment_pair],
        payment_path: vec![other_txid, miner_txid],
        linked_blocks,
        randomx_key: [0x77; 32],
    };
    Fixture {
        witness,
        txid: payment_txid,
        output_key,
        work_blob,
        other_valid_address,
    }
}

fn verify_zero(fixture: &Fixture) -> Result<PublicValues, VerifyError> {
    let encoded = fixture.witness.encode().unwrap();
    verify_with_hasher(&encoded, |key, blob| {
        assert_eq!(key, &[0x77; 32]);
        assert_eq!(blob, fixture.work_blob);
        [0u8; 32]
    })
}

#[test]
fn complete_predicate_accepts_all_supported_payment_variants() {
    for kind in [AddressKind::Standard, AddressKind::Subaddress] {
        for selector in [KeySelector::Primary, KeySelector::Additional] {
            let candidate = fixture(Config {
                kind,
                selector,
                ..Config::default()
            });
            let values = verify_zero(&candidate).unwrap();
            assert_eq!(values.statement, candidate.witness.statement);
            assert_eq!(values.txid, candidate.txid);
            assert_eq!(values.output_key, candidate.output_key);
            assert_eq!(values.abi_encode().len(), 352);
        }
    }
}

#[test]
fn every_statement_field_is_bound() {
    let baseline = fixture(Config::default());

    let mut changed = fixture(Config::default());
    changed.witness.statement.swap_id[0] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));

    let mut changed = fixture(Config::default());
    changed.witness.statement.recipient_address = baseline.other_valid_address;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));

    let changed = fixture(Config {
        winning_amount: Config::default().payment_amount + 1,
        ..Config::default()
    });
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));

    let changed = fixture(Config {
        minimum_height: Config::default().payment_height + 1,
        ..Config::default()
    });
    assert_eq!(verify_zero(&changed), Err(VerifyError::MinerTransaction));

    let mut changed = fixture(Config::default());
    changed.witness.statement.randomx_difficulty = 2;
    let encoded = changed.witness.encode().unwrap();
    assert_eq!(
        verify_with_hasher(&encoded, |_, _| [0xff; 32]),
        Err(VerifyError::Difficulty)
    );
}

#[test]
fn payment_rejects_nonzero_unlock_time_and_bad_output_selection() {
    for unlock_time in [1, 499_999_999, 500_000_000, u64::MAX] {
        let candidate = fixture(Config {
            unlock_time,
            ..Config::default()
        });
        assert_eq!(
            verify_zero(&candidate),
            Err(VerifyError::PaymentTransaction)
        );
    }

    let mut changed = fixture(Config::default());
    changed.witness.output_index = 3;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentTransaction));

    let changed = fixture(Config {
        selector: KeySelector::Additional,
        include_additional: false,
        ..Config::default()
    });
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));
}

#[test]
fn payment_rejects_out_proof_mutations_and_noncanonical_values() {
    for field in 0..3 {
        let mut changed = fixture(Config::default());
        match field {
            0 => changed.witness.out_proof.shared_secret[0] ^= 1,
            1 => changed.witness.out_proof.c[0] ^= 1,
            _ => changed.witness.out_proof.r[0] ^= 1,
        }
        assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));
    }

    let mut noncanonical = fixture(Config::default());
    noncanonical.witness.out_proof.c = [0xff; 32];
    assert_eq!(verify_zero(&noncanonical), Err(VerifyError::PaymentProof));

    let mut identity = fixture(Config::default());
    identity.witness.out_proof.shared_secret = {
        let mut encoded = [0u8; 32];
        encoded[0] = 1;
        encoded
    };
    assert_eq!(verify_zero(&identity), Err(VerifyError::PaymentProof));
}

#[test]
fn payment_rejects_rct_mutations_and_unsupported_types() {
    let mut changed = fixture(Config::default());
    changed.witness.rct_base[2 + 8] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));

    let mut changed = fixture(Config::default());
    let selected_commitment = 2 + 3 * 8 + 32;
    changed.witness.rct_base[selected_commitment] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentProof));

    let mut changed = fixture(Config::default());
    changed.witness.rct_base[0] = 7;
    assert_eq!(verify_zero(&changed), Err(VerifyError::PaymentTransaction));
}

#[test]
fn payment_rejects_ambiguous_or_malformed_encodings() {
    for changed in [
        fixture(Config {
            duplicate_primary: true,
            ..Config::default()
        }),
        fixture(Config {
            duplicate_additional: true,
            ..Config::default()
        }),
        fixture(Config {
            corrupt_output_key: true,
            ..Config::default()
        }),
        fixture(Config {
            corrupt_view_tag: true,
            ..Config::default()
        }),
        fixture(Config {
            nonzero_clear_amount: true,
            ..Config::default()
        }),
        fixture(Config {
            trailing_prefix_byte: true,
            ..Config::default()
        }),
        fixture(Config {
            trailing_rct_byte: true,
            ..Config::default()
        }),
    ] {
        assert!(verify_zero(&changed).is_err());
    }
}

#[test]
fn payment_accepts_exact_winning_amount() {
    let exact_amount = fixture(Config {
        winning_amount: Config::default().payment_amount,
        ..Config::default()
    });
    assert!(verify_zero(&exact_amount).is_ok());
}

#[test]
fn statement_rejects_zero_fields() {
    for field in 0..3 {
        let mut changed = fixture(Config::default());
        match field {
            0 => changed.witness.statement.winning_xmr_amount = 0,
            1 => changed.witness.statement.min_payment_height = 0,
            _ => changed.witness.statement.randomx_difficulty = 0,
        }
        assert_eq!(verify_zero(&changed), Err(VerifyError::Statement));
    }
}

#[test]
fn address_rejects_valid_checksum_on_wrong_network() {
    let mut wrong_network = fixture(Config::default());
    let (_, _, address) = address_material(AddressKind::Standard, 500);
    // Decode, change the network byte to testnet standard, recompute the
    // checksum, and re-encode so rejection is specifically the prefix policy.
    let mut decoded = Vec::with_capacity(69);
    let spend = point(scalar(505));
    let view = point(scalar(507));
    decoded.push(53);
    decoded.extend_from_slice(&spend.compress().to_bytes());
    decoded.extend_from_slice(&view.compress().to_bytes());
    decoded.extend_from_slice(&keccak256(&decoded)[..4]);
    wrong_network.witness.statement.recipient_address = encode_address(&decoded);
    assert_ne!(wrong_network.witness.statement.recipient_address, address);
    assert_eq!(verify_zero(&wrong_network), Err(VerifyError::Address));
}

#[test]
fn miner_transaction_rejects_mutations_before_randomx() {
    let baseline = fixture(Config::default());
    for mutation in 0..3 {
        let mut changed = baseline.witness.clone();
        match mutation {
            0 => changed.miner_transaction[0] = 1,
            1 => *changed.miner_transaction.last_mut().unwrap() = 1,
            _ => changed.miner_transaction.push(0),
        }
        let encoded = changed.encode().unwrap();
        assert_eq!(
            verify_with_hasher(&encoded, |_, _| panic!(
                "miner rejection must precede RandomX"
            )),
            Err(VerifyError::MinerTransaction)
        );
    }
}

#[test]
fn miner_transaction_accepts_sizes_and_counts_beyond_removed_caps() {
    let large_extra = fixture(Config {
        miner_extra_bytes: 2_500_001,
        ..Config::default()
    });
    assert!(large_extra.witness.miner_transaction.len() > 2_500_000);
    assert!(large_extra.witness.encode().unwrap().len() > 2_500_000);
    assert!(verify_zero(&large_extra).is_ok());

    let many_outputs = fixture(Config {
        miner_output_count: 16_385,
        ..Config::default()
    });
    assert!(verify_zero(&many_outputs).is_ok());
}

#[test]
fn inclusion_height_and_independent_paths_are_exact() {
    let accepted = fixture(Config {
        minimum_height: Config::default().payment_height,
        ..Config::default()
    });
    assert!(verify_zero(&accepted).is_ok());

    for payment_index in [0, 3, u64::MAX] {
        let mut changed = fixture(Config::default());
        changed.witness.payment_transaction_index = payment_index;
        assert_eq!(verify_zero(&changed), Err(VerifyError::Inclusion));
    }

    let mut changed = fixture(Config::default());
    changed.witness.miner_path.clear();
    assert_eq!(verify_zero(&changed), Err(VerifyError::Inclusion));

    let mut changed = fixture(Config::default());
    changed.witness.payment_path.push([0; 32]);
    assert_eq!(verify_zero(&changed), Err(VerifyError::Inclusion));

    let mut changed = fixture(Config::default());
    changed.witness.payment_path[0][0] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::Inclusion));

    let mut changed = fixture(Config::default());
    let root_offset = changed.witness.linked_blocks[0].len() - 33;
    changed.witness.linked_blocks[0][root_offset] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::Inclusion));
}

#[test]
fn block_links_accept_identity_and_maximum_chain() {
    assert!(verify_zero(&fixture(Config::default())).is_ok());
    let maximum = fixture(Config {
        link_count: MAX_BLOCK_LINKS,
        ..Config::default()
    });
    assert_eq!(maximum.witness.linked_blocks.len(), MAX_BLOCK_LINKS + 1);
    assert!(verify_zero(&maximum).is_ok());
}

#[test]
fn block_links_reject_broken_links_and_unsupported_versions() {
    let mut changed = fixture(Config {
        link_count: 2,
        ..Config::default()
    });
    changed.witness.linked_blocks[1][10] ^= 1;
    assert_eq!(verify_zero(&changed), Err(VerifyError::BlockLink));

    let mut changed = fixture(Config::default());
    changed.witness.linked_blocks[0][0] = 17;
    assert_eq!(verify_zero(&changed), Err(VerifyError::BlockLink));
}

#[test]
fn hashing_blobs_reject_malformed_encodings_before_randomx() {
    let baseline = fixture(Config::default());
    for mutation in 0..3 {
        let mut changed = baseline.witness.clone();
        match mutation {
            0 => changed.linked_blocks[0].push(0),
            1 => *changed.linked_blocks[0].last_mut().unwrap() = 0,
            _ => {
                changed.linked_blocks[0][0] = 0x90;
                changed.linked_blocks[0].insert(1, 0);
            }
        }
        let encoded = changed.encode().unwrap();
        assert_eq!(
            verify_with_hasher(&encoded, |_, _| panic!(
                "block rejection must precede RandomX"
            )),
            Err(VerifyError::BlockLink)
        );
    }
}

#[test]
fn witness_rejects_too_many_linked_blocks() {
    let mut too_many = fixture(Config {
        link_count: MAX_BLOCK_LINKS,
        ..Config::default()
    });
    too_many
        .witness
        .linked_blocks
        .push(too_many.work_blob.clone());
    assert_eq!(too_many.witness.encode(), Err(VerifyError::Witness));
}

#[test]
fn witness_wire_rejects_trailing_and_malformed_lengths() {
    let candidate = fixture(Config::default());
    let encoded = candidate.witness.encode().unwrap();
    assert_eq!(Witness::decode(&encoded).unwrap(), candidate.witness);

    let mut trailing = encoded.clone();
    trailing.push(0);
    assert_eq!(Witness::decode(&trailing), Err(VerifyError::Witness));

    let mut invalid_selector = encoded.clone();
    let selector_offset = 32
        + 95
        + 8
        + 8
        + 16
        + 4
        + candidate.witness.payment_prefix.len()
        + 4
        + candidate.witness.rct_base.len()
        + 32
        + 8;
    invalid_selector[selector_offset] = 2;
    assert_eq!(
        Witness::decode(&invalid_selector),
        Err(VerifyError::Witness)
    );

    let mut impossible_prefix = encoded;
    let prefix_length_offset = 32 + 95 + 8 + 8 + 16;
    impossible_prefix[prefix_length_offset..prefix_length_offset + 4]
        .copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(
        Witness::decode(&impossible_prefix),
        Err(VerifyError::Witness)
    );
}

#[test]
fn witness_wire_accepts_components_beyond_removed_component_caps() {
    let mut witness = fixture(Config::default()).witness;
    witness.payment_prefix.resize(2_500_001, 0);
    witness.miner_path.resize(65, [0; 32]);
    witness.linked_blocks[0].resize(129, 0);

    let encoded = witness.encode().unwrap();
    assert!(encoded.len() > 2_500_000);
    assert_eq!(Witness::decode(&encoded).unwrap(), witness);
}

#[test]
fn witness_wire_rejects_above_release_byte_limit() {
    let oversized = vec![0; MAX_WITNESS_BYTES + 1];
    assert_eq!(Witness::decode(&oversized), Err(VerifyError::Witness));

    let mut witness = fixture(Config::default()).witness;
    witness.payment_prefix.resize(MAX_WITNESS_BYTES, 0);
    assert_eq!(witness.encode(), Err(VerifyError::Witness));
}

#[test]
fn randomx_callback_is_once_on_valid_structure_and_never_on_early_rejection() {
    use core::cell::Cell;

    let candidate = fixture(Config::default());
    let encoded = candidate.witness.encode().unwrap();
    let calls = Cell::new(0);
    assert!(verify_with_hasher(&encoded, |_, _| {
        calls.set(calls.get() + 1);
        [0; 32]
    })
    .is_ok());
    assert_eq!(calls.get(), 1);

    let mut invalid = fixture(Config::default());
    invalid.witness.payment_path.clear();
    let encoded = invalid.witness.encode().unwrap();
    assert_eq!(
        verify_with_hasher(&encoded, |_, _| panic!(
            "structural rejection must precede RandomX"
        )),
        Err(VerifyError::Inclusion)
    );
}

#[test]
#[ignore = "prints the deterministic difficulty-one input used for release ELF execution"]
fn print_sp1_execution_fixture() {
    let candidate = fixture(Config {
        randomx_difficulty: 1,
        ..Config::default()
    });
    let expected = PublicValues {
        statement: candidate.witness.statement.clone(),
        txid: candidate.txid,
        output_key: candidate.output_key,
    }
    .abi_encode();
    println!(
        "witness={}",
        hex::encode(candidate.witness.encode().unwrap())
    );
    println!("public_values={}", hex::encode(expected));
}

// Synthetic transactions and mocked RandomX isolate the output identity carried
// into settlement; the contract must consume this identity independently of txid.
#[test]
fn fresh_transaction_and_swap_proof_commit_the_same_reused_output_key() {
    for kind in [AddressKind::Standard, AddressKind::Subaddress] {
        for selector in [KeySelector::Primary, KeySelector::Additional] {
            let first = fixture(Config {
                kind,
                selector,
                ..Config::default()
            });
            let mut second = fixture(Config {
                kind,
                selector,
                payment_height: Config::default().payment_height + 1000,
                minimum_height: Config::default().minimum_height + 1000,
                ..Config::default()
            });
            let (spend, view, _) = address_material(kind, 0);
            let secret = match selector {
                KeySelector::Primary => scalar(13),
                KeySelector::Additional => scalar(22),
            };
            let shared = shared_secret(secret, view);
            let output = output_material(spend, shared, 1, Config::default().payment_amount).0;
            assert_eq!(first.witness.output_index, second.witness.output_index);
            assert!(first
                .witness
                .payment_prefix
                .windows(32)
                .any(|k| k == output));
            assert!(second
                .witness
                .payment_prefix
                .windows(32)
                .any(|k| k == output));

            // Change the synthetic transaction's input image and prunable hash,
            // retaining the recipient, selected transaction key, output index,
            // selected output key and valid amount/commitment derivation.
            let image_offset = second
                .witness
                .payment_prefix
                .windows(32)
                .position(|w| w == [0x55; 32])
                .unwrap();
            second.witness.payment_prefix[image_offset..image_offset + 32]
                .copy_from_slice(&point(scalar(999)).compress().to_bytes());
            second.witness.prunable_hash = [0xa6; 32];
            second.witness.statement.swap_id = [0x22; 32];
            second.txid = txid(
                &second.witness.payment_prefix,
                &second.witness.rct_base,
                second.witness.prunable_hash,
            );
            assert_ne!(first.txid, second.txid);

            // The old proof fails, but the retained transaction secret signs
            // a fresh, valid outgoing proof bound to the new swap and txid.
            let address =
                crate::monero::decode_mainnet_address(&second.witness.statement.recipient_address)
                    .unwrap();
            assert_eq!(
                crate::monero::verify_payment(&second.witness, &address),
                Err(VerifyError::PaymentProof)
            );
            second.witness.out_proof = make_out_proof(
                second.witness.statement.swap_id,
                second.txid,
                kind,
                spend,
                view,
                secret,
            );
            assert_ne!(first.witness.out_proof, second.witness.out_proof);

            // Rebuild the synthetic inclusion commitment for the new txid.
            let miner_txid = verify_miner_transaction(&second.witness.miner_transaction)
                .unwrap()
                .0;
            let other_txid = [0x99; 32];
            let payment_pair = hash_pair(second.txid, other_txid);
            let root = hash_pair(miner_txid, payment_pair);
            second.witness.miner_path = vec![payment_pair];
            second.witness.payment_path = vec![other_txid, miner_txid];
            second.witness.linked_blocks = vec![hashing_blob([0x44; 32], root, 3, 2)];
            second.work_blob = second.witness.linked_blocks[0].clone();
            assert!(
                second.witness.statement.min_payment_height
                    > first.witness.statement.min_payment_height
            );
            let first_values = verify_zero(&first).unwrap();
            let second_values = verify_zero(&second).unwrap();
            assert_ne!(first_values.txid, second_values.txid);
            assert_ne!(
                first_values.statement.swap_id,
                second_values.statement.swap_id
            );
            assert_eq!(first_values.output_key, output);
            assert_eq!(second_values.output_key, output);
            assert_eq!(&second_values.abi_encode()[192..224], &output);
        }
    }
}
