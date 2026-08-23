# Cuprate and monero-oxide adoption review

This review compares Chainjump's Monero-facing protocol code with Cuprate and
monero-oxide. The reviewed revisions are Cuprate
[`e3a869d`](https://github.com/Cuprate/cuprate/tree/e3a869dd8cd68867adca7fddece077f4c90e07c4)
and monero-oxide
[`9e11f5c`](https://github.com/monero-oxide/monero-oxide/tree/9e11f5c0f2b18ab821192efa427c863086b51379)
(`0.1.0`).

## Decision

No Cuprate or monero-oxide crate or implementation should be added to the
production protocol or SP1 guest at this time. Both projects contain related
operations, but none is a suitable drop-in replacement for Chainjump's narrow,
fail-closed predicate.

This is not a finding that those projects are incorrect. They are designed for
general Monero node and wallet use, whereas Chainjump proves a deliberately
smaller statement over adversarial witness data. Replacing the current code
would either broaden the accepted language, retain most of the custom checks,
or add substantially more guest code and dependencies without removing a trust
boundary. In particular, the relevant monero-oxide APIs do not carry
Chainjump's required prime-subgroup and nonidentity invariants for untrusted ECC
points.

The relevant local implementations are:

- [`monero.rs`](../crates/protocol/src/monero.rs): addresses, transaction
  prefixes, transaction extra, outgoing proofs, RingCT output data, miner
  transactions, and hashing blobs;
- [`merkle.rs`](../crates/protocol/src/merkle.rs): single-leaf Monero tree
  inclusion; and
- [`difficulty.rs`](../crates/protocol/src/difficulty.rs): exact
  non-truncating difficulty comparison.

## Cuprate

Cuprate has one exact direct overlap: its proof-of-work check interprets the
hash as a little-endian `U256` and rejects multiplication overflow. This is
equivalent to Chainjump's condition that `hash * difficulty` fit in 256 bits.
See Cuprate's
[`check_block_pow`](https://github.com/Cuprate/cuprate/blob/e3a869dd8cd68867adca7fddece077f4c90e07c4/consensus/rules/src/blocks.rs#L105-L120).

The Cuprate consensus-rules crate should nevertheless not be imported for this
small predicate. It is a node-oriented, `std`-using crate with broad Cuprate and
Monero dependencies, as shown by its
[`Cargo.toml`](https://github.com/Cuprate/cuprate/blob/e3a869dd8cd68867adca7fddece077f4c90e07c4/consensus/rules/Cargo.toml#L13-L33).
The existing Chainjump implementation is narrow and covered by exact boundary
and differential tests.

A direct fixed-width `U256` implementation could be benchmarked independently
if difficulty checking becomes material to guest cost. That would be a local
optimization, not a reason to depend on or copy the Cuprate crate, and should
only be accepted after measuring SP1 cycles and resulting ELF size.

Cuprate otherwise relies on monero-oxide for most of the relevant Monero data
structures and serialization. It does not provide a narrower Chainjump payment
predicate, outgoing-proof verifier, or single-leaf inclusion API.

## monero-oxide

### ECC point semantics are an independent blocker

Chainjump treats addresses, transaction public keys, and outgoing-proof shared
points as adversarial inputs. Each must have a canonical encoding, lie in the
prime-order subgroup, and be nonidentity before it is used in a proof equation.
Those checks are explicit in Chainjump's
[`decode_nonidentity_prime_point`](../crates/protocol/src/monero.rs#L507-L513).

The equivalent monero-oxide types do not enforce that invariant at their API
boundary. `CompressedPoint::decompress` deliberately checks canonical Ed25519
encoding without checking prime-subgroup membership, and the returned generic
`Point` may therefore contain torsion or identity. This behavior is explicit in
the
[`CompressedPoint` documentation](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/ed25519/src/compressed_point.rs#L97-L113).
The address parser calls that method directly for both public keys and performs
no subsequent subgroup or identity check; see
[`Address::from_str_with_unchecked_network`](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/wallet/address/src/lib.rs#L420-L469).

The transaction-extra helper is even less suitable as a verification boundary:
when a public-key encoding cannot be decompressed, `Extra::keys` deliberately
substitutes the identity point, while canonically encoded torsion points remain
accepted. See
[`Extra::keys`](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/wallet/src/extra.rs#L246-L287).

Other monero-oxide call paths perform additional checks when their particular
wallet or signing context requires them. The objection is therefore not that
all monero-oxide ECC code is incorrect. It is that its address and extra APIs
model Monero-compatible points rather than Chainjump-valid proof inputs. Using
them would still require all of Chainjump's point validation and would not
remove the security-critical custom code. This mismatch alone rules out those
APIs as protocol replacements.

### Hashing, varints, Base58, and addresses

monero-oxide's component crates provide Keccak hashing, canonical varints,
Monero Base58, and address parsing. Chainjump already needs only small portions
of these operations.

The address API is not an equivalent validator. In addition to the ECC mismatch
above, Chainjump accepts only mainnet standard addresses and subaddresses,
whereas the library supports integrated and unofficial featured forms. A caller
would have to narrow both the address type and its points after parsing. Using
it would therefore retain Chainjump-specific validation while adding
dependencies. Replacing the existing Keccak, varint, or Base58 helpers alone
would similarly provide no semantic or audit reduction.

### Transactions and RingCT data

`Transaction<Pruned>::read` and `hash_with_prunable_hash` implement general
pruned Monero transaction parsing and transaction-ID calculation; see the
monero-oxide
[`transaction` implementation](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/src/transaction.rs#L514-L593).

That parser accepts and materializes the general transaction model. Chainjump
instead requires version 2, `unlock_time == 0`, exactly 16 ring members per
input, tagged outputs, RingCT type 6, canonical counts, and complete consumption
of each supplied transaction part. Its narrow parser materializes only the
supported outputs and additional transaction keys and scans the remaining
fields needed by the predicate. Adopting the general parser would still require
all of those postconditions and would therefore increase the guest dependency
surface without eliminating the security-critical parser.

The RingCT types similarly contain far more machinery than Chainjump needs.
The guest only reads one encrypted amount and commitment and verifies one
commitment equation; it does not verify CLSAGs, range proofs, balance, fees, or
the omitted prunable cryptography.

### Transaction extra and outgoing proofs

Transaction-extra parsing cannot be removed from the current predicate. An
ordinary Monero transaction stores its primary transaction public key, and
when needed its per-output additional public keys, in `tx_extra`. The recipient
wallet and outgoing proof use those keys. The current Monero constructor
explicitly adds them during
[`construct_tx_with_tx_key`](https://github.com/monero-project/monero/blob/83405f127d006c470f7b8715895ebb318da5fcca/src/cryptonote_core/cryptonote_tx_utils.cpp#L428-L498).
An empty `tx_extra` would therefore not describe an ordinary wallet-receivable
payment.

monero-wallet's `Extra` parser is intentionally unsuitable for this proof. Its
representation is lossy, selects fields permissively, and may stop after a
malformed field; see its
[`Extra` behavior](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/wallet/src/extra.rs#L237-L287)
and
[`read` implementation](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/wallet/src/extra.rs#L422-L433).
Chainjump instead rejects malformed trailing data, duplicate or ambiguous key
fields, invalid points, and an additional-key count different from the output
count.

monero-wallet contains related output scanning and amount-decryption logic, but
its shared-key derivation state is private and expects wallet secrets and a
complete scannable block. Chainjump receives an authenticated public
Diffie-Hellman point and verifies one decoded `OutProofV2` tuple. Neither
monero-oxide nor Cuprate exposes an equivalent verifier for this input model.

### Merkle trees and blocks

monero-oxide implements a root calculation over a complete leaf list in
[`merkle_root`](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/src/merkle.rs#L3-L76).
Chainjump instead receives one leaf, its index, the total transaction count, and
a sibling path. monero-oxide has no corresponding single-leaf inclusion
verifier, so adopting its root helper would not replace the protocol code.

Its block APIs likewise operate on complete blocks and transactions. Chainjump
accepts canonical standalone version-16 hashing blobs and independently supplied
transaction paths, so a full block parser is neither required nor a matching
interface.

### Platform support is not the objection

monero-oxide supports `no_std` when configured appropriately. The decision not
to adopt it is based on semantics, dependency breadth, guest cost, and missing
narrow APIs, not an assertion that it cannot compile for a guest. Its
feature configuration is documented in its
[`Cargo.toml`](https://github.com/monero-oxide/monero-oxide/blob/9e11f5c0f2b18ab821192efa427c863086b51379/monero-oxide/Cargo.toml#L18-L57).

Any production dependency change also changes the SP1 guest ELF and therefore
its verification key. Such churn should be accepted only for a demonstrated
security or measured performance improvement; these substitutions provide
neither.

## Permitted non-protocol use

monero-oxide may be useful as a pinned, off-guest differential-test oracle for
positive address-decoding cases, pruned transaction IDs, and complete-tree
Merkle roots. It should not be used as the rejection oracle because its parsers
accept a broader language than the Chainjump specification. Existing tests
already include vectors produced by pinned Monero C++ code, so this additional
test dependency is optional.

A future solver or witness-construction application may also choose general
Monero libraries on the host side. That is outside this repository's fixed
protocol and guest and does not justify linking those libraries into the proof
predicate.

## Reconsideration criteria

Adoption should be reconsidered only if a candidate API:

1. enforces the exact Chainjump input language and point-validity rules;
2. preserves the single outer witness envelope without adding arbitrary
   component limits;
3. replaces, rather than wraps, the relevant security-critical custom code;
4. supports the single-tuple outgoing-proof and single-leaf inclusion inputs;
5. reduces measured SP1 cycles or ELF size; and
6. passes the pinned Monero vectors and all adversarial rejection tests.

No reviewed Cuprate or monero-oxide API currently satisfies those conditions.
