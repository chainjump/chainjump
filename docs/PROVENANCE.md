# Build and source provenance

This file records the inputs used to identify the release guest and Solidity
runtime. Artifact-specific hashes are recorded in `artifacts/SHA256SUMS` and the
artifact manifest.

## Protocol source

- Specification: [`SPECIFICATION.md`](../SPECIFICATION.md), version 0.5
- Repository location: `SPECIFICATION.md`
- SHA-256: `49c5cf798527382f113b9d0de82719efa94091fc73d340361a521e4fb999bf10`

## Guest inputs

The current guest and host SDK use SP1 **6.10.0**. Exact ELF hashes, both
verification-key identifiers, source pins and execution measurements are in
[`artifacts/MANIFEST.json`](../artifacts/MANIFEST.json). The EVM vkey and native
Succinct Network VK hash are different encodings of the same verifying key.
Both are derived locally from the complete parent ELF using the light prover;
key setup does not generate a proof or contact the prover network.

- Docker image: `ghcr.io/succinctlabs/sp1:v6.10.0`
- Image digest:
  `sha256:9363a70004271de441e863612c7aefbbc5c36f371f111cd8abb1672fa5ea99f1`
- `cargo-prove`: 6.10.0, commit `d83ed91`
- Succinct Rust: `succinct-1.96.0-64bit-v3`
- Host Rust: `1.97.1`
- Two independent locked Docker builds produced byte-identical guests; see
  `artifacts/reproducibility.json` and `artifacts/SOURCE_SHA256SUMS`.

Cargo requires RandomX version 0.1.1. Its relative path dependency must be
checked out at the exact revision in the manifest, as a sibling named
`randomx-sp1`. The Docker build receives their common parent through
`--workspace-directory`. The source-checksum manifest includes the RandomX
sources and can be checked from the Chainjump repository root.

The RandomX dependency retains its canonical differential corpus and the
superscalar high-multiply scheduling correction. Its standalone ELF has a
different identity and cannot supply this parent guest's proof or vkey.
The SP1 upgrade preserves the 352-byte journal and private witness encoding.

Difficulty arithmetic uses `num-bigint` 0.4.8 with default features disabled.
The preceding fixed-limb implementation remains test-only as an independent
oracle for exact boundaries and 10,000 wide pseudo-random inputs.

The current guest lockfile audit reports no known vulnerabilities and the
upstream `bincode 1.3.3` maintenance warning. The isolated host requester audit
still reports `RUSTSEC-2026-0387` in `crypto-bigint 0.5.5`, plus maintenance
warnings. Its patched major version is incompatible with the current
SP1/elliptic-curve dependency line. Exact findings are retained in
`artifacts/dependency-audit.json`; this is not a clean host dependency audit.
The requester and its offline inspection example do not enter the guest ELF.

## Monero sources and formats

Transaction, proof, tree, hashing-blob, and difficulty behavior is pinned to
Monero commit:

```text
25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64
```

Tests include four payment vectors generated with that revision's C++ APIs for
standard/subaddress and primary/additional transaction-key selection. Each
vector pins the serialized prefix and RingCT base, complete transaction ID,
`OutProofV2` tuple, derivation, amount key and mask, encrypted and clear amount,
commitment mask, output key, view tag, and commitment. The corpus also includes
a canonical transaction ID for the supported RingCT type, the complete 32-byte
ID of an official v2 miner transaction, official tree-hash vectors, and a real
version-16 mainnet hashing blob. Unsupported versions and encodings fail closed.

## Solidity inputs

- Solidity: `0.8.35` (downloaded and selected by Foundry)
- Foundry: `1.7.1`, commit
  `4072e48705af9d93e3c0f6e29e93b5e9a40caed8`
- forge-std source bundle: `1.16.1`
- EVM revision: Prague
- via-IR: enabled
- optimizer: enabled, 10,000 runs
- metadata hash: none
- CBOR metadata: disabled
- `foundry.toml` SHA-256:
  `16df00baea4819b0c7024fdf76c3f0322a73ce57d10757d7bb8847dc78d9edf3`

The current-proof fork tests add read-only access to their public evidence
directory. Compiler, optimizer, EVM, and bytecode settings are unchanged.

`docs/GAS_DERIVATION.md` records the exact unlinked runtime size, digest,
refund opcode sequence, and conservative threshold proof. Constructor
immutables alter the deployed runtime; every deployment must additionally
record the actual on-chain code hash and constructor parameters.

## Verifier integration

The Ethereum-mainnet deployment script is pinned to the SP1 Groth16 gateway:

```text
0x397A5f7f3dBd538f23DE225B51f532c34448dA9B
```

The settlement contract additionally pins the SP1 v6.1.0 Groth16 verifier hash
prefix `0x4388a21c`. The complete verifier-key hash is
`0x4388a21c687fdd5f218d7e3d13190cac4c5355818d3605fd5fb811df468ee696`.
Proofs for every other SP1 circuit version or proof system fail before the
gateway call.

The optional fork tests check that address has code on chain ID 1 and accepts
a proof for the current parent guest through `verifyProof(bytes32,bytes,bytes)`
and the production settlement path. Fresh proof and gateway validation remain
pending for SP1 6.10.0. Superseded guest/proof bundles have been removed. No live
RPC test, paid proof request or transaction was performed for this upgrade.
