# Validation record

The following checks were completed on 2026-08-01 UTC against the source and
artifacts in this workspace. They are reproducibility evidence, not an
independent security audit.

## Guest and predicate

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --locked`: 21 passed, 0 failed, 1 deliberately
  ignored fixture-printer.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- RustSec: no known vulnerabilities; one upstream unmaintained warning is
  recorded in `PROVENANCE.md`.
- Docker SP1 build: three observed builds were byte-identical.
- ELF: 369,952 bytes; SHA-256
  `b62845cfe982f5b6f3706b68d9b212579f31d4dc993f4a964068944474f27a52`.
- Derived parent vkey:
  `0x00a52d9a646c0278860d0999fde491673e9990c57a9d7d7c478dbed5bd5e0da2`.

The complete retained ELF was executed with the deterministic difficulty-one
predicate fixture printed by `print_sp1_execution_fixture`. That execution ran
one complete RandomX call and halted successfully before the diagnostic host's
expected-value comparison. The emitted 320-byte journal exactly matched the
native predicate result and the Solidity ABI fixture. It used SP1's supported
aligned input-region reader after a bounded length peek and consumed
6,457,937,827 cycles.

- Private fixture: 1,023 bytes; SHA-256
  `772a222e6da47d71be3e381025e5824b863b2add4598b4221647fc90c8a36b91`.
- Public journal: 320 bytes; SHA-256
  `395eb061f6b26b2591a0975d583b2ba355cc01cbb1dbbc01468454b21fec5f59`.

The adjacent lightweight executor normally insists on a 32-byte expected value
because its standalone guest emits 32 bytes. A disposable worktree changed
only that diagnostic expectation to accept the exact retained 320-byte journal;
the adapter is not part of this release. The trusted adjacent checkout and its
RandomX library source remained clean and unchanged.

## Solidity

- Production build: Solidity 0.8.35, via-IR, Prague, 10,000 optimizer runs.
- `forge fmt --check` and `forge lint`: passed.
- Unit/fuzz suite: 31 passed, including 2,000 runs of the bond oracle.
- Stateful suite: both invariants passed with 512 runs, depth 128, and 65,536
  handler calls reported for each invariant; zero handler reverts.
- Coverage-oriented run (bytecode-shape regression excluded because coverage
  changes compiler instrumentation): production contract 96.58% lines,
  95.06% statements, 84.38% branches, and 100% functions.
- Optimized runtime: 5,931 bytes, with unlinked Keccak-256
  `0xec6945a295ba34313b020ed98bb85997369c36ed8ec3ac4fb9cf173194ff3233`.
- The pinned replacement-refund opcode regression and conservative gas
  derivation both passed under the production build.

The mainnet deployment script completed a non-broadcast chain-1 simulation with
the final parent vkey and valid sample economic parameters. No transaction was
broadcast and no funds were spent.

## Live verifier integration

The complete parent ELF was proven on the Succinct Prover Network mainnet:

- [request `0x53193846…e6a860`](https://explorer.succinct.xyz/request/0x53193846e9c29505acd0e9e1cf1c369827f7cea8db731226de46525e98e6a860)
  was fulfilled by Alan's Prover in 123 seconds;
- the network reported exactly 6,457,937,827 cycles and 7,810,523,222 PGU;
- SP1 6.3.1 local verification passed and rejected any journal mismatch;
- the retained SDK proof is 2,015 bytes with SHA-256
  `66cda682ef228337a093e04c4160d23740ff5df4c0c6aaf3e5c4a75f289ba5f9`;
- a read-only chain-1 `eth_call` accepted the exact parent vkey, journal, and
  proof at the canonical Groth16 gateway; and
- the independent Foundry fork regressions repeated direct gateway acceptance
  and exercised the production contract's complete settlement, txid, cleanup,
  and payout path at Ethereum block 25,658,333 (`235,166` and `1,634,861` gas
  respectively).

The request cost 3.09417389548 PROVE, exactly matching the requester balance
delta. Four earlier custom-input-reader identities/requests executed but ended
with the network's internal `PROVING_FAILURE` code and no charge; the final
guest uses SP1's supported input-region path. All successful and diagnostic
records are retained in `evidence/network-proof/` with checksums.
