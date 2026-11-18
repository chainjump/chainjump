# Validation

The [current release status](https://github.com/chainjump/chainjump-website/blob/main/docs/RELEASE_STATUS.md)
is the shared deployment record. It identifies the frozen runtime revisions and
links the completed mainnet suite, contract readback, proofs and operating evidence.
Older development narratives remain in Git history.

## Current guest evidence

The SP1 6.10.0 guest and program identities are recorded in
[artifacts/MANIFEST.json](../artifacts/MANIFEST.json). Its retained parent proof is
[the SP1 6.10.0 release proof](https://explorer.succinct.xyz/request/0x3788794b0bb312dc85115aa46cb74f5f9a1a65204dab1266081d0b4d9574572f).
The [evidence bundle](../evidence/sp1-6.10.0-network-proof/README.md) contains exact
artifact identities, local verification and gateway/fork-settlement results.

The reproduced 265,464-byte ELF executed 6,504,527,758 cycles and 7,877,040,142 PGU
with the exact 352-byte public journal. The original proof checks rejected altered
keys, output-key bytes, proof bytes and empty proofs. Those dated observations
belong to the identities and endpoints recorded in that bundle.

## Reproduction and checks

Use the pinned Rust/SP1/Foundry toolchains and clean matching sibling checkouts:

```sh
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
forge test --threads 1
forge lint
forge build --sizes
```

Follow [deployment](DEPLOYMENT.md) for byte-for-byte guest reproduction, program-key
derivation, live gateway/fork checks and immutable deployment verification.
[Provenance](PROVENANCE.md), [witness format](WITNESS_FORMAT.md) and
[gas derivation](GAS_DERIVATION.md) retain the technical references.

Local tests do not submit paid proofs or deploy contracts. Live checks must be
reported separately, including explicit skips. Historical SP1 6.3.1 and v0.4
bundles remain available for their recorded releases and compatibility tests;
they do not establish verification of a different guest.
