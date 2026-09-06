# Chainjump ETH-to-XMR intent swap

This repository implements version 0.5 of the bonded ETH-to-XMR intent-swap
specification in [SPECIFICATION.md](SPECIFICATION.md). It contains the fixed SP1
guest predicate and the immutable Ethereum settlement contract. Solver and
web-application code are deliberately out of scope.

The implementation is deployment-oriented, but it is not a statement that the
protocol is production-safe. The specification requires independent review of
the guest, Solidity accounting, verifier integration, cryptography, economics,
and privacy disclosures before real funds are used.

## What is implemented

- `crates/protocol`: canonical witness decoding and Monero parsing,
  outgoing-payment proof verification, pruned transaction IDs, transaction-tree
  inclusion, version-16 hashing-blob links, one 100,000,000-byte outer witness
  envelope, and exact non-truncating difficulty.
- `program`: one SP1 v6.3.1 guest that runs the complete predicate and commits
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

The current local validation record and clearly separated historical
live-proof/gateway evidence are in [docs/VALIDATION.md](docs/VALIDATION.md).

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
`957851b4b16a961c350cb45dab11f5409bcda407`. This release corrects RandomX
superscalar high-multiply scheduling. Cargo requires version 0.1.1, and a
reproducible Docker build must mount both sibling repositories at the pinned
revisions. Full provenance is in [docs/PROVENANCE.md](docs/PROVENANCE.md).

The decision not to add Cuprate or monero-oxide to the fixed guest is recorded
in [docs/MONERO_LIBRARY_REVIEW.md](docs/MONERO_LIBRARY_REVIEW.md).

## Test

Rust predicate tests and static checks:

```bash
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
```

Solidity unit/fuzz, stateful invariant, and lint checks:

```bash
forge test
forge lint
```

The optional read-only Ethereum fork tests verify historical SP1 proofs
through the deployed mainnet gateway and reject their old settlement journals:

```bash
ETHEREUM_MAINNET_RPC_URL='<rpc-url>' \
  forge test --match-path contracts/test/SP1GatewayFork.t.sol -vv
```

They spend no funds and skip when the environment variable is absent. Both
retained proofs belong to superseded guest identities. They exercise the live
gateway and prove that journals without the output key cannot settle the new
contract; they do not verify the current vkey.

## Reproduce the guest

Install Docker and SP1 v6.3.1, place `chainjump` and `randomx-sp1` beside one
another, and run from this repository:

```bash
rebuild_dir="$(mktemp -d)"
cargo prove build --docker --tag v6.3.1 --locked \
  --workspace-directory "$(cd .. && pwd)" \
  -p chainjump-program \
  --output-directory "$rebuild_dir"

sha256sum "$rebuild_dir/chainjump-program"
cargo prove vkey --elf "$rebuild_dir/chainjump-program"
```

Compare the result with `artifacts/chainjump-program`,
`artifacts/chainjump-program.vkey`, and `artifacts/SHA256SUMS`. The vkey must be
derived from this complete parent ELF; the adjacent RandomX program's vkey is
not reusable.

The current release identity is:

| Item | Value |
| --- | --- |
| ELF size | 421,160 bytes |
| ELF SHA-256 | `69bf56208584b9c9ae04468c51211c8adc3aae309060c256b0cae498324c67b6` |
| Parent vkey | `0x001b23c8e36754d79a501db878ef6c9e79ed97901e108b243d3564550a0bee1d` |
| Succinct Network VK hash | `0x0d91e47159d535e64a03b70f0ef6c9e74f6cbc8078422c907a6ac8aa0a0bee1d` |
| Local execution | 6,467,340,508 cycles; 7,818,182,372 PGU; exact 352-byte journal matched |

`artifacts/MANIFEST.json` binds those values to the source, toolchain, RandomX,
Monero, Solidity, and verifier pins used for this build.

The current v0.5 identity has a fresh fulfilled mainnet proof, verified on
2026-09-06:

| Item | Value |
| --- | --- |
| [Network request](https://explorer.succinct.xyz/request/0x1cccc0d3eee0353b6c6b0373a9793080dfebcc02557aa03f0cdcccddc848ca22) | `0x1cccc0d3…c848ca22`; fulfilled in 245 seconds |
| [SDK proof](evidence/current-network-proof/proof.bin) | 2,046 bytes; SHA-256 `29ef3bdbd1795bc11d155f985dfd92680a02120e336e2598a99bda00c53c0830` |
| [EVM proof](evidence/current-network-proof/proof-evm.hex) | 356 decoded bytes; exact 352-byte journal |
| Observed balance debit | 0.416666007818182372 PROVE; network settlement still pending at capture |
| Verification | SP1 local verification; gateway checks and all six production/historical fork tests through two Ethereum providers |

The [current evidence bundle](evidence/current-network-proof/README.md)
records the request, caps, balances, canonical Ethereum block, negative checks,
and checksums. This satisfies the guest's standalone release-proof gate, not
the separate live deployment test or independent-review requirements.

The preceding v0.4 identity has this archived mainnet proof:

| Item | Value |
| --- | --- |
| [Network request](https://explorer.succinct.xyz/request/0xf09870e6071c33d089d712c49fc8f90f13565842aa44d3526c880c5b08712beb) | `0xf09870e6…08712beb` |
| Execution | 6,467,335,910 cycles; 7,818,179,563 PGU |
| [SDK proof](evidence/v0.4-network-proof/proof.bin) | 2,013 bytes; SHA-256 `3527714c38d0c8eac9bb720d58045ccef2d0d2d588952b0e6f5d33b0366e28e6` |
| [EVM proof](evidence/v0.4-network-proof/proof-evm.hex) | 356 decoded bytes |
| Cost | 0.447761007818179563 PROVE |
| Verification | SP1 local verification, two Ethereum-mainnet gateway calls, and v0.4 production settlement fork tests passed |

Full v0.4 request, identity, cost, verification, and checksum evidence is in
[evidence/v0.4-network-proof/README.md](evidence/v0.4-network-proof/README.md).

The retained mainnet proof below is historical and belongs only to ELF
`b62845cf…74f27a52` / vkey `0x00a52d9a…5e0da2`:

| Item | Value |
| --- | --- |
| [Network request](https://explorer.succinct.xyz/request/0x53193846e9c29505acd0e9e1cf1c369827f7cea8db731226de46525e98e6a860) | `0x53193846e9c29505acd0e9e1cf1c369827f7cea8db731226de46525e98e6a860` |
| Execution | 6,457,937,827 cycles; 7,810,523,222 PGU |
| [SDK proof](evidence/network-proof/proof.bin) | 2,015 bytes; SHA-256 `66cda682ef228337a093e04c4160d23740ff5df4c0c6aaf3e5c4a75f289ba5f9` |
| [EVM proof](evidence/network-proof/proof-evm.hex) | 356 decoded bytes |
| Verification | SP1 local verification and Ethereum-mainnet gateway `eth_call` passed |

Full historical request, cost, diagnostic, and checksum evidence is in
[evidence/network-proof/README.md](evidence/network-proof/README.md).

## Deploy

Deployment is intentionally a separate, explicit operation. The current parent
proof gate passed on 2026-09-06. Public launch still requires independent
reviews and the solver-driven deployment test. Deployment requires selected
immutable economic parameters, an Ethereum mainnet RPC endpoint, and a funded deployer key. Follow
[docs/DEPLOYMENT.md](docs/DEPLOYMENT.md); do not deploy solely from the quick
commands in this README.

The replacement-refund gas threshold is tied to the exact compiler settings and
contract bytecode. Any production-contract, compiler, optimizer, or EVM-revision
change requires re-running the regression test and the derivation in
[docs/GAS_DERIVATION.md](docs/GAS_DERIVATION.md).
