#![no_main]

use chainjump_protocol::{verify_with_hasher, MAX_WITNESS_BYTES};
use sp1_zkvm::syscalls::syscall_hint_len;

sp1_zkvm::entrypoint!(main);

/// Read one bounded hint without passing an unchecked prover-controlled length
/// through SP1 v6.3.1's input allocation path.
fn read_bounded_witness() -> Vec<u8> {
    // HINT_LEN only peeks at the next input. Validate it before `read_vec`
    // repeats the peek and performs its rounded, eight-byte-aligned allocation.
    let length = syscall_hint_len();
    assert!(length > 0 && length <= MAX_WITNESS_BYTES);

    let bytes = sp1_zkvm::io::read_vec();
    assert_eq!(bytes.len(), length);
    bytes
}

pub fn main() {
    let witness = read_bounded_witness();
    let public_values = verify_with_hasher(&witness, |key, blob| randomx_sp1::hash(key, blob))
        .expect("invalid ETH-to-XMR swap witness")
        .abi_encode();
    sp1_zkvm::io::commit_slice(&public_values);
}
