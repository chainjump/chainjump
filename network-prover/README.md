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
ELF SHA-256:       f18cd4835a3e14bfc5152d9750091600c1919f8ef0d2ba93a08d3d9ff0d2024f
program vkey:      0x001eca13e2d00c9ce40de0137530f493c855e9af202cb22ee6b1f4da52a6006f
network VK hash:   0x0f6509f13403273901bc026e530f493c42af4d7900b2c8bb4d63e9b452a6006f
local cycles:      6,467,335,910
local PGU:         7,818,179,563
request cap:       8,000,000,000 cycles
request PGU cap:   10,000,000,000 PGU
public journal:    320 bytes
SP1 SDK:           6.3.1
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
public values:   320 bytes; SHA-256 f4787ca5fc661e9af45e7f899c2f3b745561daefb7f1e26464ea6e326a5fa6a4
```

## Build and offline validation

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

Run the complete fixed guest independently before providing any requester key.
This executes 6.47 billion SP1 instructions, so it is materially slower than
the identity-only `validate` command. SP1 6.3.1 gas metering requires roughly
2.2 GiB of shared memory even with this client's single bounded trace slot;
ensure `/dev/shm` has at least 3 GiB free before running it:

```bash
target/release/chainjump-network-prover execute \
  artifacts/chainjump-program \
  artifacts/chainjump-program.vkey
```

`execute` checks the exact 320-byte journal, instruction count, and
7,818,179,563-PGU measurement. It performs no network access, program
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

The returned Groth16 proof is accepted only after its exact 320-byte public
journal matches the fixture, SP1 6.3.1 local verification passes, and the EVM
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
