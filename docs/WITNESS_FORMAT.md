# Guest wire formats

The SP1 guest reads exactly one private vector through `sp1_zkvm::io::read_vec`.
There is no alternate input function or preliminary raw length syscall. All
integer fields and length prefixes in that vector are little-endian. The
canonical decoder rejects empty input, unrepresentable or out-of-bounds
lengths, noncanonical inner Monero encodings, and any trailing byte. It places
no protocol-specific byte limit on the complete witness or its transaction
components.

## Private witness

Fields appear in this exact order:

| Field | Encoding |
| --- | --- |
| `swap_id` | 32 raw bytes |
| `recipient_address` | exactly 95 ASCII bytes |
| `winning_xmr_amount` | `u64` little-endian |
| `min_payment_height` | `u64` little-endian |
| `randomx_difficulty` | `u128` little-endian |
| `payment_prefix` | `u64` byte length, then bytes |
| `rct_base` | `u64` byte length, then bytes |
| `prunable_hash` | 32 raw bytes |
| `output_index` | `u64` little-endian |
| `key_selector` | one byte: `0` primary, `1` additional |
| `shared_secret` | 32-byte compressed Edwards point |
| `c` | 32-byte canonical scalar |
| `r` | 32-byte canonical scalar |
| `miner_transaction` | `u64` byte length, then bytes |
| `payment_transaction_index` | `u64` little-endian |
| `miner_path` | `u64` count, then 32-byte sibling hashes |
| `payment_path` | `u64` count, then 32-byte sibling hashes |
| `linked_blocks` | `u64` count, then count `u64`-length-prefixed blobs |
| `randomx_key` | exactly 32 bytes |

Transaction parts, paths, hashing blobs, and the complete witness have no
separate protocol size cap. Every declared length must be representable by the
guest and fit completely within the supplied vector. The inclusion verifier
derives and enforces each path's exact length from the authenticated transaction
count, and the canonical hashing-blob parser consumes each blob exactly.
`linked_blocks` contains one to 65 blobs, representing at most 64 commitment
links. `linked_blocks[0]` is the payment block and the final element is the
RandomX work block.

The `payment_prefix`, `rct_base`, miner transaction, and hashing blobs are raw
canonical Monero serialization—not hex strings. The payment must have current
RingCT type 6 (`RCTTypeBulletproofPlus`), tagged-key outputs, and exactly 16 ring
members per input. Every hashing blob must have major version 16. The proof tuple
is decoded binary `OutProofV2` data, not Monero's textual Base58 envelope.

`Witness::encode` and `Witness::decode` in `chainjump-protocol` are the canonical
implementation of this outer framing.

## Public journal

On success the guest commits exactly 320 bytes equal to:

```solidity
abi.encode(
    bytes32 swap_id,
    bytes recipient_address_ascii,
    uint64 winning_xmr_amount,
    uint64 min_payment_height,
    uint128 randomx_difficulty,
    bytes32 txid
)
```

This is standard Solidity ABI, including a dynamic offset, a 32-byte length of
95, and one zero padding byte. No packed encoding, leading framing, or trailing
data is present. The guest derives `txid`; it is not a trusted witness field.

The settlement contract reconstructs the first five fields from the live award
and appends the caller-supplied `txid`. A proof verifies only if those exact
bytes match the guest journal.
