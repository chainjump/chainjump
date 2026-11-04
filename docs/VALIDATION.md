# Validation record

## SP1 6.10.0 upgrade (2026-11-03–04 UTC)

The current guest was rebuilt twice from identical sources in independent
Docker build directories, using the locked SP1 6.10.0 image and Succinct Rust
1.96.0 toolchain. Both 265,464-byte outputs have SHA-256
`32c40b4af7818afbe7d4be7c95b4814ee86b816bf065179c8eb53c12c08f2ec2`.
The current ELF, locally derived vkey, source checksums, reproducibility and
audit records are in `artifacts/`. Superseded ELFs, keys and network-proof
bundles were removed; earlier validation records remain in Git history.

This upgrade preserves the protocol v0.5 witness and 352-byte journal,
RandomX hashing implementation, production Solidity source and verifier route.
The EVM vkey and Succinct Network VK hash change with the guest; exact values
and execution measurements are recorded in `artifacts/MANIFEST.json`.

## Offline checks

Both rebuilt guests executed successfully with the light prover and canonical
gas metering. Chainjump reproduced the exact 352-byte journal at
6,504,527,758 cycles and 7,877,040,142 PGU. The standalone RandomX guest matched
the selected Monero block's PoW hash at 6,485,505,563 cycles and 7,857,197,602
PGU. Both fit the existing cycle and PGU limits. Runs used a single trace slot
and a 3,200 MiB memory cap, sequentially, with no OOM events.

The native protocol suite passed all 35 tests, with the fixture printer
intentionally ignored. Workspace formatting and strict release Clippy passed.
The adjacent RandomX native suite passed 45 tests, with its unchanged deep
differential audit intentionally ignored; its workspace Clippy also passed.

All 12 requester tests passed, including the current ELF's EVM and network key
identities and fixed input/output fixtures. Requester formatting and strict
release Clippy passed, including the offline guest-inspection example. The
standalone RandomX requester passed its seven tests and strict release Clippy.

The 42 Solidity unit, fuzz and invariant tests passed with one test thread.
Both invariants ran 512 times with 65,536 handler calls each. Solidity
formatting and lint passed. The two optional current-release gateway tests
compiled and skipped with no RPC URL. Their historical embedded proofs were
removed; they require fresh `evidence/current-network-proof` files.

Guest reproduction and local host checks run in isolated network namespaces.
Cargo uses one compilation job and bounded systemd scopes. Guest key setup and
execution use SP1's light prover. No local proof generation, paid network
request, live RPC test, Ethereum/Monero transaction or deployment was performed.

## Dependency audit

The guest lockfile has no reported vulnerabilities and retains the upstream
`bincode 1.3.3` maintenance warning. Compatible Tokio, TLS and compression
fixes were applied to the host requester. Its raw audit still reports
`RUSTSEC-2026-0387` in transitive `crypto-bigint 0.5.5`, plus maintenance
warnings. The patched major version is incompatible with the current
SP1/elliptic-curve dependency line. Exact findings are in
`artifacts/dependency-audit.json`; the host audit is not clean.

## Remaining release gates

The new guest has no retained network proof. Fresh proof verification, gateway
acceptance and production-settlement fork validation remain pending. Deployment
preparation rejects this candidate before credentials or network calls are
used. Independent reviews and the solver-driven deployment test remain
separate requirements. Historical proofs cannot satisfy these gates.

## Reproduce the checks

From the repository root:

```sh
cargo fmt --all -- --check
cargo test --release --workspace --locked --offline -- --test-threads=1
cargo clippy --release --workspace --all-targets --locked --offline -- -D warnings
cargo fmt --manifest-path network-prover/Cargo.toml --all -- --check
cargo test --release --manifest-path network-prover/Cargo.toml --target-dir target --locked --offline -- --test-threads=1
cargo clippy --release --manifest-path network-prover/Cargo.toml --target-dir target --all-targets --locked --offline -- -D warnings
forge fmt --check
forge test --offline --threads 1 --no-match-contract SP1GatewayForkTest
forge lint
sha256sum --check artifacts/SOURCE_SHA256SUMS
(cd artifacts && sha256sum --check SHA256SUMS)
```

The independent guest-build commands are in `README.md`. Host intermediates
are shared in `../.cargo-build`; final host executables remain in each
repository's `target/`. Do not export `CARGO_BUILD_BUILD_DIR` globally because
SP1's native executor also runs a nested Cargo build.
