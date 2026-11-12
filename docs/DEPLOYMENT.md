# Ethereum mainnet deployment

Independent review is not required before real-fund deployment. The independent
reviews described in `SECURITY.md` and the protocol specification are strongly
recommended before large amounts of real funds are risked. The operator must
still complete the technical deployment checks below. No command here is an
authorization to spend proving credits, ETH, or deployer funds.

## 1. Freeze and reproduce the guest

Check out this repository and `randomx-sp1` as siblings. The latter must be at
the clean revision recorded in `artifacts/MANIFEST.json`. From this repository:

```bash
release_build="$(mktemp -d)"
cargo prove build --docker --tag v6.10.0 --locked \
  --workspace-directory "$(cd .. && pwd)" \
  -p chainjump-program \
  --output-directory "$release_build"

cmp artifacts/chainjump-program "$release_build/chainjump-program"
(cd artifacts && sha256sum --check SHA256SUMS)
```

Derive the vkey from the reproduced parent ELF and compare it byte-for-byte:

```bash
derived_vkey="$(SP1_PROVER=light cargo prove vkey \
  --elf "$release_build/chainjump-program" | tail -n 1)"
expected_vkey="$(tr -d '\r\n' < artifacts/chainjump-program.vkey)"
test "$derived_vkey" = "$expected_vkey"
```

Execute the complete ELF on the retained predicate fixture. The exact release
ELF must have a fresh fulfilled parent proof, successful SP1 6.10.0 local
verification, and successful read-only gateway call before deployment. This
gate passed for SP1 6.10.0 on 2026-11-12. Its evidence is retained under
`evidence/sp1-6.10.0-network-proof/`. Both configured Chainstack endpoints also
passed all six production-settlement/historical fork tests at finalized block
26,395,438. Recheck the retained evidence and live verifier before deployment.
The earlier SP1 6.3.1 bundle under `evidence/current-network-proof/` is historical.
The proofs
under `evidence/v0.4-network-proof/` and `evidence/network-proof/` belong to
superseded guest identities and cannot satisfy this step.
A proof or vkey from that historical identity or from the standalone RandomX
repository is not reusable. Any ELF change creates a new identity and requires
a new parent proof.

The v0.5 output-key nullifier changes the settlement ABI. The RandomX v0.1.1
correction also changes the guest identity while preserving that ABI and the
352-byte journal. Deploy a new contract with the corrected guest's vkey and use
the matching solver release; an existing immutable deployment cannot adopt the
new guest through a client update.

The recipient-bound output nullifier additionally changes contract behavior:
`usedOutputKey(bytes32)` now takes
`keccak256(abi.encode(recipientAddress, outputKey))`. Use a new contract deployment
and the matching solver lookup. This change preserves the guest ELF, vkeys,
352-byte journal, and settlement ABI; it does not require rebuilding the guest.

The isolated [`network-prover`](../network-prover/README.md) package performs
this fixed-fixture execution, one explicitly capped Succinct Network request,
local proof verification, and read-only Ethereum gateway call. It is testing
and release-evidence tooling only: it plays no role in the Chainjump protocol,
is not called or trusted by the guest or contract, and is separate from the
production `chainjump-solver` requester. Follow its preflight and one-shot
recovery procedure rather than submitting through an ad hoc SDK example.

## 2. Freeze the Solidity runtime

Run all checks from a clean source tree:

```bash
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
forge test --threads 1
forge lint
forge build --sizes
```

Review `docs/GAS_DERIVATION.md`. If production contract source, compiler
settings, optimizer settings, or supported EVM gas rules changed, stop and
re-derive `MIN_GAS_BEFORE_REFUND` before continuing.

## 3. Choose immutable parameters

The operator must record and review:

- `CHAINJUMP_PROGRAM_VKEY`: exact vkey derived above;
- `CHAINJUMP_BOND_BPS`: positive deployment-wide solver bond rate;
- `CHAINJUMP_AUCTION_SECONDS`: positive auction duration;
- `CHAINJUMP_MIN_SETTLEMENT_WINDOW_SECONDS`: positive minimum window; and
- `CHAINJUMP_MAX_SETTLEMENT_WINDOW_SECONDS`: maximum at least the minimum.

All duration and rate values must fit `uint32`. The constructor rejects a zero
verifier/vkey, a non-contract verifier, zero durations/rate, and inverted
window bounds. There is no administrator and no later parameter update.

## 4. Simulate

Use a trusted Ethereum-mainnet RPC endpoint. Keep the private key out of shell
history and source control; an encrypted keystore or isolated deployment
environment is preferable to a long-lived exported variable.

Set the variables required by `DeployEthXmrIntentSwap.s.sol`:

```bash
export ETHEREUM_MAINNET_RPC_URL='<trusted-rpc-url>'
export DEPLOYER_PRIVATE_KEY='<deployment-key>'
export CHAINJUMP_PROGRAM_VKEY='<0x-prefixed-parent-vkey>'
export CHAINJUMP_BOND_BPS='<reviewed-uint32>'
export CHAINJUMP_AUCTION_SECONDS='<reviewed-uint32>'
export CHAINJUMP_MIN_SETTLEMENT_WINDOW_SECONDS='<reviewed-uint32>'
export CHAINJUMP_MAX_SETTLEMENT_WINDOW_SECONDS='<reviewed-uint32>'
```

The script checks `block.chainid == 1` and hard-pins the Ethereum SP1 Groth16
gateway. The deployed contract separately hard-pins the SP1 v6.1.0 Groth16
route selector `0x4388a21c`. Run a non-broadcast simulation and inspect its
trace and predicted address. Immediately before deployment, independently
confirm that this exact gateway route is still live and resolves to the reviewed
v6.1.0 verifier:

```bash
forge script contracts/script/DeployEthXmrIntentSwap.s.sol:DeployEthXmrIntentSwap \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL" -vvvv
```

## 5. Broadcast once

After the operator confirms the source, artifact hashes, parent
proof verification, parameters, sender, nonce, fee settings, and predicted
address:

```bash
forge script contracts/script/DeployEthXmrIntentSwap.s.sol:DeployEthXmrIntentSwap \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL" \
  --broadcast -vvvv
```

Do not retry blindly after an ambiguous RPC response. First resolve the sender
nonce and transaction status on chain.

## 6. Post-deployment verification

For the emitted deployment address, confirm chain ID, bytecode presence, every
immutable getter, and zero counters:

```bash
test "$(cast chain-id --rpc-url "$ETHEREUM_MAINNET_RPC_URL")" = 1
cast code "$DEPLOYED_ADDRESS" --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'SP1_VERIFIER()(address)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'SP1_VERIFIER_SELECTOR()(bytes4)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'PROGRAM_VKEY()(bytes32)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'BOND_BPS()(uint32)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'AUCTION_SECONDS()(uint32)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'MIN_SETTLEMENT_WINDOW_SECONDS()(uint32)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'MAX_SETTLEMENT_WINDOW_SECONDS()(uint32)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
cast call "$DEPLOYED_ADDRESS" 'intentCounter()(uint256)' \
  --rpc-url "$ETHEREUM_MAINNET_RPC_URL"
```

Record the transaction hash, block number/hash, deployer, constructor values,
contract address, actual on-chain runtime byte length, and
`cast keccak "$(cast code ...)"`. Constructor immutables mean this deployed
code hash will differ from the unlinked hash in `GAS_DERIVATION.md`.

Finally, repeat the parent proof `eth_call` against the canonical gateway from
the same trusted RPC view and publish enough non-secret data for independent
verification. Never publish the prover's private witness.
