# Chainjump network proof test client

This package is **testing and release-evidence tooling only**. It plays no role
in the Chainjump protocol. The guest does not call it, the settlement contract
does not trust it, and the production solver does not execute it. Removing this
package does not change the guest ELF, program vkey, contract behavior, or any
protocol-validity rule.

The client has one narrow purpose: obtain and independently validate a
pre-deployment Succinct Network Groth16 proof for the exact reviewed
`chainjump-program` release. It refuses every other ELF, vkey, witness, public
journal, SP1 proof mode, circuit route, and resource-limit identity. The fixed
difficulty-one fixture is public synthetic test data, not a live swap witness.
It still executes the complete RandomX guest path; difficulty one only makes
the final target predicate deterministic.

This client is not the Chainjump solver's prover implementation. The production
solver has a separate state-bound, crash-recoverable requester that constructs
each live payment witness and binds every paid request to the corresponding
swap. Evidence obtained here cannot settle an unrelated live intent and is not
an authorization to deploy or risk funds.

Every paid test request uses the explicit point-in-time prover whitelist in
`fixtures/prover-whitelist.txt`, currently matching the reviewed example in
`chainjump-solver`. Availability and membership must be reviewed again before
spending; this list is test assignment policy, not a Chainjump protocol rule.

## Pinned release identity

```text
ELF SHA-256:       32c40b4af7818afbe7d4be7c95b4814ee86b816bf065179c8eb53c12c08f2ec2
program vkey:      0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796
network VK hash:   0x34a2db1155acd42d2d3940e75d722f3943e04fbd280842b35717eb24458d0796
local cycles:      6,504,527,758
local PGU:         7,877,040,142
request cap:       8,000,000,000 cycles
request PGU cap:   10,000,000,000 PGU
public journal:    352 bytes
SP1 SDK:           6.10.0
proof mode:        Groth16
gateway:           0x397A5f7f3dBd538f23DE225B51f532c34448dA9B
gateway route:     0x4388a21c
```

SP1 exposes two deterministic identifiers for the same verifying key. The
BN254-compressed `program vkey` is supplied to the Ethereum verifier; Succinct
Network registration and proof requests use the native eight-word `network VK
hash`. The client derives and checks both from the pinned ELF and never
interchanges them.

The fixture hashes must match `artifacts/MANIFEST.json`:

```text
witness:       1,038 bytes; SHA-256 ef6474dd95cca7e381a8b0bc6c72193dba8fe3c55c7d7337b6cd8effe56093ae
public values:   352 bytes; SHA-256 9b9bdc905f3818a483e56b3289f499afcf000e59d0a2019753ea30ccd97d333d
```

## Build and offline validation

The earlier SP1 6.3.1 v0.5 proof was fulfilled and locally/gateway verified on
2026-09-06. Public evidence is retained in
[`../evidence/current-network-proof`](../evidence/current-network-proof/README.md),
including the two-provider production-settlement fork checks. That evidence covers
its original identity. The SP1 6.10.0 guest's own proof passed local, gateway, and
production-settlement fork verification on 2026-11-12; see
[`../evidence/sp1-6.10.0-network-proof`](../evidence/sp1-6.10.0-network-proof/README.md).

Run from the `chainjump` repository root. Keeping the target directory at the
root lets this host-only nested workspace reuse the SP1 dependency cache
without entering the guest workspace or changing its lockfile.

```bash
CARGO_TARGET_DIR=target cargo test \
  --manifest-path network-prover/Cargo.toml \
  --release --locked --offline

CARGO_TARGET_DIR=target cargo build \
  --manifest-path network-prover/Cargo.toml \
  --release --locked --offline

target/release/chainjump-network-prover validate \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey
```

`validate` performs no network access and cannot submit a request.

The 2026-09-06 host dependency patch updates only `h2` to 0.4.16 and
`chacha20` to 0.10.2 in this package's lockfile. It removes
`RUSTSEC-2026-0258` and the yanked-version warning without changing SP1 6.3.1,
the root guest lockfile, the guest ELF, or either program-key identifier.
`cargo audit --deny yanked` passes; nine upstream maintenance warnings and two
`lru` unsoundness warnings remain for separate review. All 12 release-profile
tests pass, including local derivation of both program-key identifiers from
the retained ELF. This host-only patch does not require a new network proof.
That SP1 6.3.1 guest's previously pending fresh-proof gate was subsequently
closed by the evidence linked above.

Run the complete fixed guest independently before providing any requester key.
This executes 6.50 billion SP1 instructions, so it is materially slower than
the identity-only `validate` command. SP1 gas metering requires roughly
2.2 GiB of shared memory even with this client's single bounded trace slot;
ensure `/dev/shm` has at least 3 GiB free before running it:

```bash
target/release/chainjump-network-prover execute \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey
```

`execute` checks the exact 352-byte journal, instruction count, and
7,877,040,142-PGU measurement. It performs no network access, program
registration, proof generation, or paid request. `prove` repeats the same
complete local execution immediately before authorizing its one network
request.

## Read-only account check

The requester key must be a dedicated Succinct Network account, stored outside
the repository in an owner-only regular file. Do not copy a key into this
repository. Do not use the requester nonce concurrently from another process.

```bash
target/release/chainjump-network-prover account \
  /absolute/private/path/succinct-requester.key
```

This prints the current balance and a bounded 10-billion-PGU quote. It does not
register a program or submit a proof request. The market signal's underlying
timestamp must be no more than one hour old; its source can advance less often
than the immediate request-parameter RPC. Every request still uses that
immediate RPC price, a 20% buffer, the funded balance check, and the mandatory
operator total-cost cap.

## Submit exactly once

`prove` performs a complete local execution first and refuses to spend unless
the resulting journal and exact cycle count match the retained release record.
The final argument is a mandatory operator cap expressed as an exact decimal
amount of PROVE. The current quote's worst case must fit both that cap and the
requester balance.

```bash
install -d -m 0700 out/current-network-proof

target/release/chainjump-network-prover prove \
  /absolute/private/path/succinct-requester.key \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey \
  out/current-network-proof/request-id \
  out/current-network-proof/proof.bin \
  out/current-network-proof/proof-evm.hex \
  '<maximum-PROVE-cost>'
```

The program registration is idempotent, but the proof request is paid. Never
retry `prove` after an ambiguous response. Before invoking the paid RPC, the
client writes and synchronizes the exact signed protobuf request to
`request-id.signed-request.bin`, then writes the `pending` request journal. It
calls the RPC directly exactly once; it does not use the SDK convenience
method's fresh-nonce retry loop.

Use `resume` after an interruption. For a recorded request ID it only resumes
waiting. For a `pending` journal, it will replay the identical signed bytes only
while the same requester nonce and signed deadline remain current. This can
recover the original request but cannot authorize a second protocol request.
If the nonce advanced, it refuses to send anything and requires requester
history inspection:

```bash
target/release/chainjump-network-prover resume \
  /absolute/private/path/succinct-requester.key \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey \
  out/current-network-proof/request-id \
  out/current-network-proof/proof.bin \
  out/current-network-proof/proof-evm.hex
```

After finding the exact accepted ID in requester history, bind it to the
pending journal without sending a request:

```bash
target/release/chainjump-network-prover adopt-request \
  out/current-network-proof/request-id \
  '<0x-prefixed-request-id>'
```

The returned Groth16 proof is accepted only after its exact 352-byte public
journal matches the fixture, SP1 6.10.0 local verification passes, and the EVM
proof bytes begin with the pinned `0x4388a21c` route selector.

## Read-only Ethereum verification

Use a trusted Ethereum-mainnet RPC endpoint. This command issues only
`eth_chainId` and `eth_call`; the binary contains no Ethereum signer and cannot
broadcast an EVM transaction.

```bash
EVM_RPC_URL='<trusted-ethereum-mainnet-rpc>' \
target/release/chainjump-network-prover evm-verify \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey \
  out/current-network-proof/proof.bin
```

After review, publish only non-secret proof evidence with checksums. Never use
this fixture or tool as a substitute for a full solver-driven dust swap.
