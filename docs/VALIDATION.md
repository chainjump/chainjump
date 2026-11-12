# Validation record

Current source uses SP1 6.10.0; its rebuilt identity and offline execution
measurements are in `artifacts/MANIFEST.json`. Its proof gate passed on 2026-11-12.
The dated records below retain their original release identities.

As of 2026-11-12, independent review is not required before real-fund deployment;
it is strongly recommended before large amounts of real funds are risked. Dated
references below to independent-review requirements describe the earlier policy.
See [SECURITY.md](../SECURITY.md) for the current policy.

## SP1 6.10.0 release proof (2026-11-12 UTC)

A clean locked Docker build reproduced the 265,464-byte guest exactly, using the
retained image digest and RandomX source revision. All 12 release-requester tests
passed, including derivation of both program-key identifiers. The complete local
execution and network execution matched 6,504,527,758 cycles, 7,877,040,142 PGU,
and the exact 352-byte public journal.

Exactly one paid request, `0x3788794b0bb312dc85115aa46cb74f5f9a1a65204dab1266081d0b4d9574572f`,
was fulfilled by Alan 1 in 219 seconds. SP1 6.10.0 local verification passed.
The operator cap was 9 PROVE, the signed worst-case cost 8.529553 PROVE, and the
observed requester debit 2.24127223266 PROVE. Network settlement was still marked
UNSETTLED at evidence capture.

Both configured Chainstack endpoints accepted the proof at finalized block
26,395,438, hash `0x68ed116be766237a07643f0eb4f675ec01683153138867f58a55037c6ad24b60`.
Both rejected the September vkey, changed output-key bytes, changed proof bytes,
and an empty proof. The requester's gateway check and all six
`SP1GatewayForkTest` cases passed through each endpoint with no skips. These are
two endpoint observations from the same provider, not independent infrastructure
or transaction-privacy qualification. These checks signed no Ethereum or Monero
transaction. See [the current evidence bundle](../evidence/sp1-6.10.0-network-proof/README.md).

Release validation also passed formatting, release workspace Clippy with warnings
denied, 35 Rust tests (one optional native test ignored), Forge formatting/lint,
42 contract tests, and the contract size check. The six network fork cases were
skipped in the offline contract run and passed separately through both endpoints
as recorded above. Artifact, guest-source, and evidence checksums passed.

## Historical SP1 6.3.1 v0.5 release proof (2026-09-06 UTC)

The retained 421,160-byte combined guest now has its own fulfilled mainnet
Groth16 proof. Request
`0x1cccc0d3eee0353b6c6b0373a9793080dfebcc02557aa03f0cdcccddc848ca22`
was fulfilled by Mintair 2 in 245 seconds. This closes the standalone guest
proof gate; it does not complete the solver-driven deployment test or the
independent-review requirements.

- The complete local execution and network execution both reported exactly
  6,467,340,508 cycles and 7,818,182,372 PGU. The public journal is exactly
  352 bytes, SHA-256
  `9b9bdc905f3818a483e56b3289f499afcf000e59d0a2019753ea30ccd97d333d`.
- SP1 SDK 6.3.1 locally verified the downloaded proof with the locally
  derived key. Both program-key identifiers and the ELF hash are unchanged.
- Two independent Ethereum-mainnet providers accepted the proof at finalized
  block 25,920,368, hash
  `0xde5ad25c3035aaa6dd77ab27c9a4503d0c4af65708c23f9fb5e20c0d0227b8b3`.
  Both rejected the old vkey, a changed output-key word, changed proof bytes,
  and empty proof bytes. The requester's read-only gateway command also passed.
- All six `SP1GatewayForkTest` cases passed without skips through each
  provider. The current proof settles through the production contract,
  pays the winner, consumes the txid and recipient-bound output nullifier,
  and deletes the live record. A substituted output key reverts without
  consuming either map or paying out. Pre-existing unallocated ETH at the
  deterministic fork deployment address remains unchanged.
- `cargo test --workspace --locked --offline -j 1` passes all 35 native tests,
  with the fixture printer intentionally ignored. The separate requester's
  12 release-profile tests pass with `--locked --offline`.
- `forge test --threads 1` passes all 42 offline tests, including both
  512-run/65,536-call invariants; the six mainnet tests were then run explicitly
  through both providers as described above. Use the explicit CLI thread limit:
  an initial invocation without it exposed process-environment interference
  between deployment-script test cases. Solidity formatting and lint pass.
- The unchanged guest, lockfile, source checksums, and production runtime are
  retained. Changes are public proof evidence, verification tests, and
  release documentation; the new Foundry file permission is read-only.

Exactly one paid request was submitted, with a 10-PROVE operator ceiling and
an 8.316666-PROVE signed worst-case cost. The observed requester balance debit
was 0.416666007818182372 PROVE; network settlement was still marked unsettled
at evidence capture. No Ethereum or Monero transaction was signed or
broadcast. See [`evidence/current-network-proof`](../evidence/current-network-proof/README.md)
for public receipts, cost observations, and checksums. The previous v0.4
bundle is preserved byte-for-byte under `evidence/v0.4-network-proof`.
Records below describe earlier release states.

## Recipient-bound output nullifier (2026-09-05 UTC)

Settlement now consumes `keccak256(abi.encode(recipientAddress, outputKey))`.
The transaction-ID nullifier remains global within the deployment. All guest
source checksums, the retained ELF, both vkeys, and the 352-byte journal are
unchanged; no guest rebuild or proof generation was needed for this change.

- `forge test`: 42 passed, 0 failed. The four optional mainnet fork tests were
  skipped because `ETHEREUM_MAINNET_RPC_URL` was not configured.
- The new regression settles a duplicate key for another recipient first and
  then successfully settles the original swap. It also confirms that a shared
  txid is still rejected across recipients. Existing tests retain same-recipient
  replay rejection, fresh-output acceptance, proof binding, and rollback of both
  nullifiers on failed proof verification or payout.
- A fixed hash vector checks the exact `abi.encode(bytes,bytes32)` encoding
  against the solver's matching Rust fixture.
- Solidity formatting and lint passed. Both invariants passed with 512 runs and
  65,536 handler calls each, with zero handler reverts.
- The runtime is 6,259 bytes, Keccak-256
  `0xe21a02a2fa88f6b3208c3d043b3ee3be0f531ba180d927c4ec45bbb42f5d1f13`.
  The regenerated refund sequence retains its prior gas bounds; the updated
  offsets and derivation are in `docs/GAS_DERIVATION.md`.

Deployment is deferred. A new contract and matching solver lookup are required;
existing immutable deployments keep their original nullifier semantics. The
records below describe earlier source revisions.

## RandomX v0.1.1 compatibility (2026-09-05 UTC)

The current guest links the corrected RandomX v0.1.1 release at
`957851b4b16a961c350cb45dab11f5409bcda407`. The contract, private witness,
352-byte public journal, and output-key nullifier behavior are unchanged.

- Two locked SP1 6.3.1 Docker builds, including a separate checkout with a
  fresh target directory, produced the same 421,160-byte guest, SHA-256
  `69bf56208584b9c9ae04468c51211c8adc3aae309060c256b0cae498324c67b6`.
  Cargo requires RandomX version 0.1.1 and the lockfile updates only the four
  RandomX workspace packages. Source and artifact checksums bind this build.
- All 35 native protocol tests passed, with the fixture printer deliberately
  ignored. Workspace formatting and strict Clippy passed. RandomX's release
  workspace suite passed all 45 tests, with one deliberately ignored deep audit.
- All 44 contract tests passed, including both invariants and four read-only
  mainnet fork tests with historical proofs. Solidity formatting and lint passed.
- The complete rebuilt guest executed locally and matched the retained
  352-byte journal exactly. It measured 6,467,340,508 cycles and 7,818,182,372
  PGU, within the existing 8-billion-cycle and 10-billion-PGU limits. The
  temporary inspection program used one SP1 gas-trace slot and was removed
  from source after measurement.
- Local SP1 key setup derived both release identities from the rebuilt ELF;
  their exact values and execution measurements are in `artifacts/MANIFEST.json`.
- All 12 isolated requester tests passed, including the independent identity
  derivation check. Its release executable built and strict release Clippy
  passed. The CLI accepts the corrected artifact and rejects the preceding
  output-key guest by its ELF hash, without network access.

No proof generation, paid request, Ethereum/Monero transaction, or deployment
was performed. The corrected combined guest still requires its own fresh
fulfilled proof and local/gateway verification before deployment. The
standalone RandomX proof and historical Chainjump proofs cannot satisfy that gate.

## Original output-key nullifier build (v0.5, 2026-09-05 UTC)

This section records the preceding build against RandomX v0.1.0. Its guest
identity and measurements are historical and are superseded by the record above.

These checks cover the authenticated output key added to the guest journal and
the deployment-wide `usedOutputKey` settlement nullifier. They are engineering
evidence, not an independent security audit.

- `cargo fmt --all -- --check` and strict workspace Clippy passed.
- `cargo test --workspace --locked`: 35 passed, with one ignored fixture printer.
  All four standard/subaddress and primary/additional-key variants authenticate
  the exact output key. A regression constructs distinct synthetic txids, swap
  messages, and heights with the same output key and verifies both journals;
  its RandomX callback is mocked, as in the other native predicate tests.
- Solidity formatting and lint passed. The 34 unit/fuzz tests and four
  deployment-script tests passed; both invariants passed with 512 runs and
  65,536 handler calls each. Regressions cover a reused key under a fresh txid,
  fresh outputs to a reused address, output-key proof binding, and rollback of
  both nullifiers when proof verification or payout fails.
- Four read-only mainnet fork tests passed via `https://ethereum.publicnode.com`:
  the gateway accepts both retained historical proofs, while the new production
  contract rejects their journals without output keys. The first attempted
  endpoint, `ethereum-rpc.publicnode.com`, failed DNS resolution.
- The locked SP1 v6.3.1 Docker build used a clean worktree of the pinned RandomX
  revision. The guest ELF is 421,120 bytes (496 bytes larger than v0.4), SHA-256
  `be153ce017264b9724a3111fa2d166d24cec7e224f8528c3503a7e975c592bac`.
- The complete ELF executed successfully through the SP1 6.3.1 light executor
  with one gas-trace slot. A temporary inspection binary ran the retained
  1,038-byte witness and compared the exact 352-byte journal to the native
  fixture. It measured 6,467,336,252 cycles and 7,818,180,139 PGU, increases of
  342 cycles and 576 PGU over v0.4. The journal SHA-256 is
  `9b9bdc905f3818a483e56b3289f499afcf000e59d0a2019753ea30ccd97d333d`.
  The inspection binary was removed from source after measurement.
- All 12 isolated proof-tool tests and strict release Clippy passed, including
  independent derivation of the EVM vkey and Succinct Network VK hash from the
  pinned ELF. The identifiers and measurements are in `artifacts/MANIFEST.json`.
- Solidity runtime is 6,224 bytes, unlinked Keccak-256
  `0x38d317a534806aa2514beee0dcfedc0a7b412a272148c5bb33d2d672f6bf253b`.
  The updated refund-path derivation retains a conservative 25,047-gas margin.

No paid proof request, Ethereum transaction, or deployment was made for v0.5.
A fresh fulfilled proof and its local/gateway verification remain required
before deployment. Both retained proof directories below belong to superseded
identities and cannot satisfy that gate.

## Archived v0.4 validation

The remainder records checks completed on 2026-08-02 through 2026-08-27 UTC
against v0.4 source and artifacts. References to the current release or proof
in this archived record mean v0.4, not the output-key nullifier release.

## Guest and predicate

- `cargo fmt --all -- --check`: passed.
- `cargo test --workspace --locked`: 34 passed, 0 failed, 1 deliberately
  ignored fixture-printer.
- `cargo clippy --workspace --all-targets --locked -- -D warnings`: passed.
- RustSec: no known vulnerabilities; one upstream unmaintained warning is
  recorded in `PROVENANCE.md`.
- The production `BigUint` difficulty predicate matched the arithmetic body of
  the previous limb implementation at exact boundaries and for 10,000 wide
  pseudo-random `(hash, difficulty)` pairs. The limb implementation is retained
  only as this independent test oracle.
- Four payment vectors generated by pinned Monero C++ APIs passed for
  standard/subaddress and primary/additional transaction keys. The test checks
  their complete pruned transaction IDs and `OutProofV2` tuples as well as every
  pinned derivation, amount, mask, output key, view tag, and commitment.
- The official v2 coinbase fixture matched its complete 32-byte Monero-derived
  transaction ID, not only its four-byte filename prefix.
- Regression witnesses above the removed transaction and collection caps but
  below the single 100,000,000-byte witness envelope passed. A witness above
  that release envelope, malformed lengths, trailing data, and excessive
  block-link counts failed closed.
- An incremental final-source Docker SP1 rebuild completed successfully and
  matched the retained ELF byte-for-byte.
- ELF: 420,624 bytes; SHA-256
  `f18cd4835a3e14bfc5152d9750091600c1919f8ef0d2ba93a08d3d9ff0d2024f`.
- Derived parent vkey:
  `0x001eca13e2d00c9ce40de0137530f493c855e9af202cb22ee6b1f4da52a6006f`.

The complete retained ELF was executed with the deterministic difficulty-one
predicate fixture printed by `print_sp1_execution_fixture`. That execution ran
one complete RandomX call and halted successfully. The emitted 320-byte journal
exactly matched the native predicate result and the Solidity ABI fixture. The
guest consumed its only input with one direct `read_vec` call and consumed
6,467,335,910 cycles. A repeat metered execution through the isolated test-only
`network-prover` client on 2026-08-27 produced the same journal and cycle count
and measured 7,818,179,563 PGU. It used no key or network access and plays no
role in the Chainjump protocol. The ELF is 3,496 bytes larger than the preceding
retained guest release.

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
- Unit/fuzz suite: 32 passed, including 2,000 runs of the floor-divided bond path and a
  regression proving wrong or truncated SP1 route selectors fail before the
  gateway call.
- Deployment-script suite: 4 passed, covering its mainnet gate, private-key
  check, environment narrowing, and successful immutable deployment.
- Stateful suite: both invariants passed with 512 runs and 65,536 handler calls
  at depth 128 and reported zero handler reverts.
- Optimized runtime: 6,369 bytes, with unlinked Keccak-256
  `0xca20326b75c9b3af6059540ed933d49742468da924a1eca5484182e8e2ca9753`.
- The behavioral replacement-refund regressions and conservative gas derivation
  passed under the production build.

The deployment script completed an isolated chain-1 test deployment with the
final constructor interface and valid sample parameters. No Ethereum
transaction was broadcast and no funds were spent.

Four optional Ethereum-mainnet fork tests pass when enabled: direct gateway and
complete production-settlement paths for both the current and historical
proofs. They passed through two independent RPC providers on 2026-08-27.

## Current live proof and verifier integration

One capped request was submitted for the exact current ELF and distinct
Succinct Network program hash:

- [request `0xf09870e6…08712beb`](https://explorer.succinct.xyz/request/0xf09870e6071c33d089d712c49fc8f90f13565842aa44d3526c880c5b08712beb)
  was fulfilled on 2026-08-27 UTC;
- the network reported exactly 6,467,335,910 cycles and 7,818,179,563 PGU,
  matching the complete metered local execution;
- SP1 6.3.1 local verification passed after the exact 320-byte journal matched;
- the retained 2,013-byte SDK proof has SHA-256
  `3527714c38d0c8eac9bb720d58045ccef2d0d2d588952b0e6f5d33b0366e28e6`;
- read-only chain-1 `eth_call` verification passed through two independent RPC
  providers at the canonical Groth16 gateway; and
- the current-proof Foundry fork tests passed through both providers, repeating
  direct gateway verification and exercising complete create, bid, settlement,
  txid-consumption, cleanup, and payout against the production contract.

The requester balance moved from 39.046965468800847946 to
38.599204460982668383 PROVE, an exact cost of 0.447761007818179563 PROVE. The
request's signed worst case was 8.947761 PROVE under an explicit 10-PROVE
operator cap. All current evidence and checksums are retained in
`evidence/v0.4-network-proof/`.

During the first live registration preflight, validation exposed that SP1's
BN254-compressed Ethereum vkey and native Succinct Network VK hash are distinct
identifiers for the same key. No proof request had yet been signed or submitted.
The isolated requester and production solver now derive, pin, and use each only
in its correct domain. A separate offline test derives both identities from the
exact ELF.

## Historical live verifier integration

A superseded parent ELF was proven on the Succinct Prover Network mainnet:

- [request `0x53193846…e6a860`](https://explorer.succinct.xyz/request/0x53193846e9c29505acd0e9e1cf1c369827f7cea8db731226de46525e98e6a860)
  was fulfilled by Alan's Prover in 123 seconds;
- the network reported exactly 6,457,937,827 cycles and 7,810,523,222 PGU;
- SP1 6.3.1 local verification passed and rejected any journal mismatch;
- the retained SDK proof is 2,015 bytes with SHA-256
  `66cda682ef228337a093e04c4160d23740ff5df4c0c6aaf3e5c4a75f289ba5f9`;
- a read-only chain-1 `eth_call` accepted the exact parent vkey, journal, and
  selector-prefixed proof at the canonical Groth16 gateway; and
- the independent Foundry fork regressions repeated direct gateway acceptance
  and exercised the production contract's complete settlement, txid, cleanup,
  and payout path at Ethereum block 25,658,333 (`234,903` and `1,669,518` gas
  respectively).

The historical request cost 3.09417389548 PROVE, exactly matching the requester
balance delta. Four earlier custom-input-reader identities/requests executed
but ended with the network's internal `PROVING_FAILURE` code and no charge. All
historical successful and diagnostic records are retained in
`evidence/network-proof/` with checksums. None verifies the current vkey.
