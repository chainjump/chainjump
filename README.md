# Chainjump ETH-to-XMR intent swap

This repository implements version 0.5 of the bonded ETH-to-XMR intent-swap
specification in [SPECIFICATION.md](SPECIFICATION.md). It contains the fixed SP1
guest predicate and the immutable Ethereum settlement contract. Solver and
web-application code are deliberately out of scope.

The implementation is deployment-oriented, but it is not a statement that the
protocol is production-safe. The specification requires independent review of
the guest, Solidity accounting, verifier integration, cryptography, economics,
and privacy disclosures before real funds are used.

The SP1 6.10.0 guest is a locally rebuilt candidate. Its new program identity
requires fresh network proof and gateway validation before deployment. Older
guest artifacts and proofs have been removed. No live network test or
transaction was performed for this upgrade.

## What is implemented

- `crates/protocol`: canonical witness decoding and Monero parsing,
  outgoing-payment proof verification, pruned transaction IDs, transaction-tree
  inclusion, version-16 hashing-blob links, one 100,000,000-byte outer witness
  envelope, and exact non-truncating difficulty.
- `program`: one SP1 v6.10.0 guest that runs the complete predicate and commits
  exactly the 352-byte Solidity ABI journal.
- `contracts/src`: the four-transition bonded auction and settlement contract,
  with the SP1 v6.1.0 Groth16 route selector fixed in bytecode.
- `contracts/script`: a chain-ID-locked Ethereum-mainnet deployment script using
  the canonical SP1 Groth16 gateway.
- `contracts/test`: unit, fuzz, callback/reentrancy, gas-regression, invariant,
  cross-language journal, and live-gateway fork tests.
- `network-prover`: an isolated pre-deployment proof requester for testing and
  release evidence only. It plays no role in the Chainjump protocol and is not
  used or trusted by the guest, contract, or production solver.

The current local validation record is in [docs/VALIDATION.md](docs/VALIDATION.md).

The contract consumes the Monero txid and
`keccak256(abi.encode(recipientAddress, outputKey))` on successful settlement.
Repeated output keys are rejected for the same recipient, while a settlement
for a different recipient cannot consume that recipient's output key. This is
not a guarantee of global Monero output uniqueness or spendability.

The successful path is:

```text
create funded intent -> highest-XMR auction -> solver pays XMR
  -> combined SP1 proof -> permissionless settlement -> winner receives principal + bond
```

With no bid, expiration returns the principal after the auction. With a winning
bid but no settlement, expiration returns the principal and winner bond to the
user at the deadline. Terminal transfers are exact-or-revert and remain
retryable if the recipient rejects ETH.

## Security boundary

The proof authenticates one supported payment-shaped transaction, its inclusion
commitment, bounded hashing-blob links, and one chosen-key RandomX target hit. It
does **not** prove that the blocks are on Monero's canonical chain, that the key
is Monero's epoch key, that transaction inputs/signatures/range proofs are valid,
or that the output is spendable on the canonical chain. It is not a Monero light
client. See [SECURITY.md](SECURITY.md) before using the code.

Only guest-compatible recipient addresses are supported: 95-character mainnet
standard addresses or subaddresses whose spend and view points are canonically
encoded, prime-order, and nonidentity. A solver must run the exact guest-compatible
validator and reject the intent before bidding if any address check fails;
Monero wallet RPC `validate_address` alone is insufficient. The complete
pre-bid requirement is specified in [SPECIFICATION.md](SPECIFICATION.md#21-intent-terms).

## Pinned dependencies

The guest uses the adjacent trusted `../randomx-sp1` v0.1.1 checkout at commit
`a51cbed4e364e0a346e9e3f1c48e7468757d081b`. This source retains the corrected RandomX
superscalar high-multiply scheduling. Cargo requires version 0.1.1, and a
reproducible Docker build must mount both sibling repositories at the pinned
revisions. Full provenance is in [docs/PROVENANCE.md](docs/PROVENANCE.md).

The decision not to add Cuprate or monero-oxide to the fixed guest is recorded
in [docs/MONERO_LIBRARY_REVIEW.md](docs/MONERO_LIBRARY_REVIEW.md).

## Test

Rust predicate tests and static checks:

```bash
cargo fmt --all -- --check
cargo test --release --workspace --locked
cargo clippy --release --workspace --all-targets --locked -- -D warnings
```

Solidity unit/fuzz, stateful invariant, and lint checks:

```bash
forge test --threads 1 --no-match-contract SP1GatewayForkTest
forge lint
```

After fresh proof evidence has been produced in `evidence/current-network-proof`,
the optional read-only Ethereum fork tests verify the current guest through
the deployed mainnet gateway and the production settlement contract:

```bash
ETHEREUM_MAINNET_RPC_URL='<rpc-url>' \
  forge test --match-path contracts/test/SP1GatewayFork.t.sol -vv
```

They spend no funds and skip when the environment variable is absent. They
require current proof files; these are intentionally absent from this upgrade.

## Reproduce the guest

Install Docker and SP1 v6.10.0, place `chainjump` and `randomx-sp1` beside one
another, and run from this repository:

```bash
rebuild_dir="$(mktemp -d)"
cargo prove build --docker --tag v6.10.0 --no-docker-cache --locked \
  --workspace-directory "$(cd .. && pwd)" \
  -p chainjump-program --binaries chainjump-program \
  --output-directory "$rebuild_dir"

sha256sum "$rebuild_dir/chainjump-program"
SP1_PROVER=light cargo prove vkey --elf "$rebuild_dir/chainjump-program"
```

Compare the result with `artifacts/chainjump-program`,
`artifacts/chainjump-program.vkey`, and `artifacts/SHA256SUMS`. The vkey must be
derived from this complete parent ELF; the adjacent RandomX program's vkey is
not reusable.

The current release identity is:

| Item | Value |
| --- | --- |
| ELF size | 265,464 bytes |
| ELF SHA-256 | `32c40b4af7818afbe7d4be7c95b4814ee86b816bf065179c8eb53c12c08f2ec2` |
| Parent vkey | `0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796` |
| Succinct Network VK hash | `0x34a2db1155acd42d2d3940e75d722f3943e04fbd280842b35717eb24458d0796` |
| Local execution | 6,504,527,758 cycles; 7,877,040,142 PGU; exact 352-byte journal matched |

`artifacts/MANIFEST.json` binds those values to the source, toolchain, RandomX,
Monero, Solidity, and verifier pins used for this build.

The SP1 6.10.0 candidate has no retained network proof. Older ELFs, keys and
proof bundles have been removed. Obtain and verify a fresh proof for these
exact identities before deployment; local build and execution checks do not
close that gate.

## Deploy

Deployment is intentionally a separate, explicit operation. The current parent
proof gate remains pending. Public launch also requires independent
reviews and the solver-driven deployment test. Deployment requires selected
immutable economic parameters, an Ethereum mainnet RPC endpoint, and a funded deployer key. Follow
[docs/DEPLOYMENT.md](docs/DEPLOYMENT.md); do not deploy solely from the quick
commands in this README.

The replacement-refund gas threshold is tied to the exact compiler settings and
contract bytecode. Any production-contract, compiler, optimizer, or EVM-revision
change requires re-running the regression test and the derivation in
[docs/GAS_DERIVATION.md](docs/GAS_DERIVATION.md).

## Shared Cargo intermediates

Sibling checkouts use `../.cargo-build` through `.cargo/config.toml`. Final host
binaries remain under each repository's `target/`; existing deployment paths
still apply. Compatible dependencies share intermediates. Incremental builds
and development/test debug information are disabled, and release profiles are
aligned to avoid unnecessary variants. Keep host lockfiles aligned when updating
SP1. Do not export `CARGO_BUILD_BUILD_DIR` globally: SP1's native executor runs
a nested Cargo build with a separate lock.

The cache is disposable and can be removed when no builds are running. Guest
reproduction uses isolated directories so it cannot reuse a previous guest build.
