# Security scope

This is a research protocol implementation. Deployment mechanics, reproducible
guest identity, and extensive automated tests do not replace independent audits.
Independent review is not required before real-fund deployment. Independent
review of the protocol, implementation, economics, and operations is strongly
recommended before large amounts of real funds are risked. Operators remain
responsible for deployment decisions and exposure limits.

## What an accepted proof says

Subject to SP1 soundness and the pinned cryptographic implementations, an
accepted proof establishes that:

- a canonically parsed version-2, `unlock_time == 0`, RingCT type-6 pruned
  transaction with tagged outputs and 16-member input rings has one
  authenticated output for the awarded mainnet standard address or subaddress;
- the decoded committed amount is at least the winning quote;
- the computed payment and miner transaction IDs independently reach the root
  committed by the payment hashing blob;
- the miner input height meets the signed minimum height;
- zero to 64 version-16 hashing-blob links connect the payment blob to the
  selected work blob; and
- complete `RandomX(randomx_key, work_blob)` under one otherwise unconstrained
  private key meets the requested little-endian difficulty.

The public journal binds the deployment-domain swap ID, exact 95-byte recipient,
winning amount, minimum height, difficulty, derived Monero transaction ID, and
authenticated selected output key. On successful settlement the contract consumes
the transaction ID and `keccak256(abi.encode(recipientAddress, outputKey))`.
A fresh txid cannot reuse a previously settled output for the same exact
recipient. A different recipient cannot consume that recipient's output key,
and fresh outputs to a reused address remain valid.

## What it does not say

In particular, the proof does not establish:

- canonical-chain membership, greatest work, confirmations, or finality for any
  Monero block;
- use of Monero's actual RandomX epoch key or network difficulty;
- validity of transaction inputs, CLSAGs, range proofs, balance, fees, key images,
  or general consensus acceptance;
- that the recipient can spend the output on the canonical Monero chain;
- that work occurred after intent creation or before the EVM deadline;
- independent work for swaps whose histories share a qualifying work blob; or
- output uniqueness across different recipients or outside successful settlements
  for the same exact recipient in this deployment. Earlier external payments,
  unselected outputs, failed or expired swaps, and other deployments remain
  outside the output-key nullifier guarantee.

The design explicitly assumes that sufficient chosen-key target work cannot be
obtained for a work block that was never included in the configured Monero
blockchain, and treats one-block inclusion as sufficient. That is a materially
narrower and different trust model from a Monero light client.

## Operational requirements

- Users must obtain the current Monero tip from independent endpoints and sign
  `minPaymentHeight` as one greater than the highest observed tip.
- Before bidding, solvers must validate the recipient exactly as the fixed guest
  does: 95-character Base58 and checksum, configured mainnet standard-address or
  subaddress prefix, canonical spend and view points, prime-order subgroup
  membership, and nonidentity for both points. Monero wallet RPC
  `validate_address` is not sufficient. A solver must reject the intent and must
  not bid if any of these checks fails; validation after winning or paying is too
  late.
- Solvers must also preflight the amount, height, difficulty, link budget,
  proving latency, EVM deadline, and replacement-refund behavior before bidding.
- A solver must use a distinct Monero transaction ID and selected output key per
  successful swap in this deployment.
- A bidding address that cannot accept a 10,000-gas ETH call accepts permanent
  forfeiture risk when displaced.
- Contract users and winners must be able to accept exact native-ETH terminal
  transfers; a rejecting receiver leaves the transition live and retryable.
- EVM timestamps, not block numbers, govern every auction and deadline boundary.
- Economic parameters must be modeled and checked by the operator. A bond
  penalizes default; it does not make a fraudulent but proof-valid certificate
  harder to produce.

## Immutable deployment boundary

The verifier, SP1 v6.1.0 Groth16 route selector (`0x4388a21c`), parent program
vkey, economic parameters, network/version domain, maximum link count, and gas
policy are immutable. Upgrades require a new deployment. Existing swaps stay
governed by the contract they funded.

SP1 gateway owners can freeze the pinned route. Freezing can remove settlement
availability, but a proof cannot select a different registered route because
the contract checks its selector before calling the gateway. This residual
liveness authority is accepted; future intents can move to a newly deployed
contract set, while existing intents retain their ordinary expiration path.

The 100,000-gas replacement threshold applies only to the pinned Solidity
0.8.35 via-IR Prague runtime described in `docs/GAS_DERIVATION.md`. Re-derive it
for any changed source, toolchain, optimizer setting, or supported gas schedule.

## Review status

Automated tests cover the predicate domains, ABI binding, contract transitions,
reentrancy callbacks, payout rollback, gas behavior, and stateful collateral
invariants. A retained proof is also checked against the live Ethereum SP1
gateway. No independent audit report is included in this repository.
