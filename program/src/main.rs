#![no_main]

use chainjump_protocol::verify_with_hasher;

sp1_zkvm::entrypoint!(main);

pub fn main() {
    let witness = sp1_zkvm::io::read_vec();
    let public_values = verify_with_hasher(&witness, |key, blob| randomx_sp1::hash(key, blob))
        .expect("invalid ETH-to-XMR swap witness")
        .abi_encode();
    sp1_zkvm::io::commit_slice(&public_values);
}
