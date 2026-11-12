# Build and source provenance

The SP1 6.10.0 build is identified by `artifacts/MANIFEST.json` and its checksum
files. Its clean build reproduction and fulfilled proof are recorded in
[`evidence/sp1-6.10.0-network-proof`](../evidence/sp1-6.10.0-network-proof/README.md).
The detailed SP1 6.3.1 build and proof record below is retained as history;
its proofs do not cover the upgraded ELF.

This file records the inputs used to identify the release guest and Solidity
runtime. Artifact-specific hashes are recorded in `artifacts/SHA256SUMS` and the
artifact manifest.

## Protocol source

- Specification: [`SPECIFICATION.md`](../SPECIFICATION.md), version 0.5
- Repository location: `SPECIFICATION.md`
- SHA-256: `49c5cf798527382f113b9d0de82719efa94091fc73d340361a521e4fb999bf10`

This digest records the specification at the retained guest builds. The
2026-11-12 deployment-policy clarification makes independent review optional
before deployment and strongly recommends it before large amounts of real funds
are risked. It changes no guest predicate or contract behavior; the build-time
specification digest in the artifact manifest remains historical provenance.

The recipient-bound output nullifier changes the specification and Solidity
runtime while preserving every guest source checksum, the retained ELF, and
both verification-key identifiers.

## Guest inputs

SP1 derives two identifiers from the same guest verifying key. Ethereum uses
the BN254-compressed program vkey
`0x001b23c8e36754d79a501db878ef6c9e79ed97901e108b243d3564550a0bee1d`;
Succinct Network program registration and requests use the native digest
`0x0d91e47159d535e64a03b70f0ef6c9e74f6cbc8078422c907a6ac8aa0a0bee1d`.
The release requester derives and checks both from the retained ELF.

- SP1 guest/SDK version: `6.3.1`
- Docker image: `ghcr.io/succinctlabs/sp1:v6.3.1`
- Image digest:
  `sha256:0942a27dbe8e38f4b14f3732e779df4027b17bde93e9fbc9e8c773c15eb63400`
- `Cargo.lock` SHA-256:
  `f2fbe63b5a84bc50ca706bf0b6fa05a2351f3efdad952e2a12baabeb06d834e4`
- Vkey CLI: installed `cargo-prove` from the exact `v6.3.1` tag,
  commit `8252c2905ce32964df68248117015c61ebb854db`, binary SHA-256
  `e21aa7bd13ace2049ca5115ba89236cbf1d3cf716aa6dafc35c10fab6ac7e969`
- Adjacent `randomx-sp1` revision:
  `957851b4b16a961c350cb45dab11f5409bcda407`
- Adjacent description at build: `v0.1.1`, clean worktree

Cargo requires version 0.1.1 to reject older sibling checkouts. The dependency
is a relative path, so its version alone does not cryptographically pin it.
Reproduction requires checking out that exact clean revision as a sibling named
`randomx-sp1`. The Docker build must receive their common parent through
`--workspace-directory`; the default single-repository mount cannot resolve
the dependency.

The RandomX dependency is treated as trusted for this implementation. Its
repository retains its own differential corpus, reproducible standalone ELF,
vkey, live-network proof, and attribution. None of that standalone program
identity transfers to this parent guest.

Version 0.1.1 corrects superscalar high-multiply register reuse and instruction
group parameters. Its `hash(key, blob)` API is unchanged, but the corrected
implementation requires a rebuilt Chainjump ELF and new program identities.
The 352-byte output-key journal and private witness encoding are unchanged.

Difficulty arithmetic uses `num-bigint` 0.4.8 with default features disabled,
locked to crates.io checksum
`c89e69e7e0f03bea5ef08013795c25018e101932225a656383bd384495ecc367`.
The preceding fixed-limb arithmetic body remains test-only as an independent
oracle for exact boundaries and 10,000 wide pseudo-random inputs.

Program-key setup is local. SP1's `NetworkProver::setup` name refers to the
client used for remote proof requests, but in v6.3.1 that method delegates to
the client's in-process `SP1LightNode`, which disassembles the ELF and runs the
CPU setup implementation locally. The historical proof client derived its vkey
that way before requesting a remote proof. The current vkey is also reproduced
locally with the installed `cargo-prove` vkey command; neither identity accepts
a vkey supplied by a remote fulfiller.

A RustSec advisory scan on 2026-08-02 reported no known vulnerabilities in the
125 locked crates. It reported one allowed maintenance warning,
`RUSTSEC-2025-0141`, for `bincode 1.3.3`. That crate is an upstream transitive
dependency of the pinned `sp1-zkvm`/`sp1-lib` 6.3.1 stack; it is not selected
directly by this project. Reassess the warning when upgrading SP1.

The isolated `network-prover` host package has its own lockfile and directly
uses `bincode 1.3.3` only to serialize SP1's public test stdin in the network
wire format. That testing and release-evidence package is excluded from the
guest source checksums and does not enter the guest ELF, vkey, or protocol.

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
the current parent-guest proof through `verifyProof(bytes32,bytes,bytes)` and
the production settlement path. On 2026-09-06, all six current/historical
cases passed through two independent providers at finalized block 25,920,368.
The current proof's identity, request, execution, cost observations, locally
verified SDK serialization, EVM encoding, public journal, and Ethereum checks
are recorded in `evidence/current-network-proof/README.md`.

Historical proofs remain under `evidence/v0.4-network-proof` and
`evidence/network-proof`. Their gateway acceptance and rejection by the
current production journal are covered separately; neither can authorize
settlement under the current vkey.
