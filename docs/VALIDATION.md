# Validation record

The following checks were completed on 2026-08-02 UTC against the source and
artifacts in this workspace. They are reproducibility evidence, not an
independent security audit.

## Guest and predicate

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --locked`: 29 passed, 0 failed, 1 deliberately
  ignored fixture-printer.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- RustSec: no known vulnerabilities; one upstream unmaintained warning is
  recorded in `PROVENANCE.md`.
- The production `BigUint` difficulty predicate matched the arithmetic body of
  the previous limb implementation at exact boundaries and for 10,000 wide
  pseudo-random `(hash, difficulty)` pairs. The limb implementation is retained
  only as this independent test oracle.
- Docker SP1 build: one final-source build completed successfully.
- ELF: 418,976 bytes; SHA-256
  `83454156e181d5d7d220657a25208b1dbba8cdb82d272dbc2921aab5592cc164`.
- Derived parent vkey:
  `0x00185582261b3ea230df6abf45ea8465a99af45f6b20be2b8a6e93409f56df66`.

The complete retained ELF was executed with the deterministic difficulty-one
predicate fixture printed by `print_sp1_execution_fixture`. That execution ran
one complete RandomX call and halted successfully. The emitted 320-byte journal
exactly matched the native predicate result and the Solidity ABI fixture. The
guest consumed its only input with one direct `read_vec` call and consumed
6,467,336,763 cycles. The ELF is 288 bytes smaller than the preceding release at
commit `70ddedb`. Cycle totals are not directly comparable because the current
16-member ring changes the transaction ID, tree root, and RandomX input.

- Private fixture: 1,038 bytes; SHA-256
  `ef6474dd95cca7e381a8b0bc6c72193dba8fe3c55c7d7337b6cd8effe56093ae`.
- Public journal: 320 bytes; SHA-256
  `f4787ca5fc661e9af45e7f899c2f3b745561daefb7f1e26464ea6e326a5fa6a4`.

The adjacent lightweight executor normally insists on a 32-byte expected value
because its standalone guest emits 32 bytes. A disposable worktree changed
only that diagnostic expectation to accept the exact retained 320-byte journal;
the adapter is not part of this release. The trusted adjacent checkout and its
RandomX library source remained clean and unchanged.

## Solidity

- Production build: Solidity 0.8.35, via-IR, Prague, 10,000 optimizer runs.
- `forge fmt --check` and `forge lint`: passed.
- Unit/fuzz suite: 32 passed, including 2,000 runs of the bond oracle.
- Deployment-script suite: 4 passed, covering its mainnet gate, private-key
  check, environment narrowing, and successful immutable deployment.
- Stateful suite: both invariants passed with 512 runs, depth 128, and 65,536
  handler calls reported for each invariant; zero handler reverts.
- Coverage-oriented run (bytecode-shape regression excluded because coverage
  changes compiler instrumentation): production contract 96.77% lines,
  97.50% statements, 100% branches, and 100% functions; deployment script 100%
  in every category. The three reported uncovered production lines are inline
  assembly calls that Foundry does not instrument; dedicated behavior and
  opcode-shape tests exercise all three.
- Optimized runtime: 5,924 bytes, with unlinked Keccak-256
  `0x4679ec29a82785ea3661dc04052dcd3ecab0a8fa98bb32025478188ede4d7a24`.
- The pinned replacement-refund opcode regression and conservative gas
  derivation both passed under the production build.

The deployment script completed an isolated chain-1 test deployment with the
final constructor interface and valid sample parameters. No Ethereum
transaction was broadcast and no funds were spent.

## Current proof status

No proof request was submitted for the current ELF/vkey, so there is no current
parent proof or current PGU measurement. Vkey setup and complete guest execution
were local and consumed no PROVE. The last recorded requester balance remains
3.08331284851 PROVE; it was not queried or changed during this validation.

## Historical live verifier integration

A superseded parent ELF was proven on the Succinct Prover Network mainnet:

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

The historical request cost 3.09417389548 PROVE, exactly matching the requester
balance delta. Four earlier custom-input-reader identities/requests executed
but ended with the network's internal `PROVING_FAILURE` code and no charge. All
historical successful and diagnostic records are retained in
`evidence/network-proof/` with checksums. None verifies the current vkey.
