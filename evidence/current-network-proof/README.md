# Current v0.5 Chainjump proof evidence

On 2026-09-06, the exact retained combined `chainjump-program` guest was
executed locally and proven once through the Succinct Network mainnet auction.
SP1 SDK 6.3.1 verified the downloaded Groth16 proof against the key derived from
the retained ELF and required the exact 352-byte public journal.

This closes the current guest's standalone release-proof gate. It does not
replace the solver-driven deployment test, independent reviews, or permission
to deploy or risk funds. The requester is testing-only tooling; the fixture is
public synthetic data, not a live payment witness. No Ethereum or Monero
transaction was signed or broadcast.

## Identity and request

| Item | Value |
| --- | --- |
| Guest-input source revision | `967bb9e4c1c070421faad56a7e7d13987609d5ef` |
| RandomX source revision | `957851b4b16a961c350cb45dab11f5409bcda407` |
| ELF SHA-256 | `69bf56208584b9c9ae04468c51211c8adc3aae309060c256b0cae498324c67b6` |
| ELF size | 421,160 bytes |
| Ethereum program vkey | `0x001b23c8e36754d79a501db878ef6c9e79ed97901e108b243d3564550a0bee1d` |
| Succinct Network VK hash | `0x0d91e47159d535e64a03b70f0ef6c9e74f6cbc8078422c907a6ac8aa0a0bee1d` |
| [Network request](https://explorer.succinct.xyz/request/0x1cccc0d3eee0353b6c6b0373a9793080dfebcc02557aa03f0cdcccddc848ca22) | `0x1cccc0d3eee0353b6c6b0373a9793080dfebcc02557aa03f0cdcccddc848ca22` |
| Fulfiller | Mintair 2, `0x5380d2bd50fd183b0d5d24888e05dfd4dd7d7e4d` |
| Network duration | 245 seconds, 19:30:02–19:34:07 UTC |
| Local and network execution | 6,467,340,508 cycles; 7,818,182,372 PGU |
| Decoded public journal | 352 bytes; SHA-256 `9b9bdc905f3818a483e56b3289f499afcf000e59d0a2019753ea30ccd97d333d` |
| [SDK proof](proof.bin) | 2,046 bytes; SHA-256 `29ef3bdbd1795bc11d155f985dfd92680a02120e336e2598a99bda00c53c0830` |
| [EVM proof](proof-evm.hex) | 356 decoded bytes; selector `0x4388a21c` |

All six explicitly approved prover addresses were present in the network's
`GetProversByUptime(high_availability_only=false)` response before submission.
The request retained that exact six-address whitelist, rather than adding the
five other addresses returned by the network. The sanitized
[network receipt](network-receipt.json) records the fulfilled request and exact
execution measurements, without artifact URLs or signed request bytes.

## Cost

The operator ceiling was 10 PROVE. The signed request's 10-billion-PGU limit
and 790,000,000-PROVE-wei/PGU price ceiling bounded its total cost at
8.316666 PROVE, including the 0.416666-PROVE base fee.

The requester balance decreased from 233.355038382906290015 to
232.938372375088107643 PROVE: **0.416666007818182372 PROVE**. This exactly
matches the base fee plus the measured PGU at the network's reported clearing
price of 1 PROVE wei/PGU. Network settlement was still marked `UNSETTLED` when
captured; this is the observed balance debit, not an assertion of final
network settlement. [Cost record](cost-summary.json)

## Ethereum and production-contract verification

Two independent configured providers agreed on finalized Ethereum-mainnet
block 25,920,368, hash
`0xde5ad25c3035aaa6dd77ab27c9a4503d0c4af65708c23f9fb5e20c0d0227b8b3`,
and the canonical gateway's runtime hash. At that exact canonical block, both
providers accepted the valid proof and reverted for the old vkey, a changed
output-key word in the journal, changed proof bytes, and an empty proof. The
requester CLI's read-only gateway check also passed through both providers.
[Verification record](evm-verification.json)

All six `SP1GatewayForkTest` cases passed without skips through each provider
at the same finalized block. The current-proof test exercises successful
production settlement, exact winner payout, transaction-ID consumption,
recipient-bound nullifier consumption, live-record deletion, and rollback
when a substituted output key is rejected. Another recipient's nullifier and
the raw output-key mapping entry remain unused. Any pre-existing ETH at the
deterministic CREATE address remains unallocated and is preserved.

The fixture commits a synthetic swap ID. The fork-only test transplants an
otherwise normally created and bid live record to that ID; it does not claim
that this fixture proof can settle an arbitrary address-derived live swap.
Historical gateway acceptance and rejection of legacy journals without an
authenticated output key remain covered by four additional fork tests.

## Reproduce verification without spending

From the repository root, with the pinned requester binary built:

```bash
(cd artifacts && sha256sum --check SHA256SUMS)
(cd evidence/current-network-proof && sha256sum --check SHA256SUMS)

target/release/chainjump-network-prover validate \
  artifacts/chainjump-program artifacts/chainjump-program.vkey

EVM_RPC_URL='<trusted-Ethereum-mainnet-RPC>' \
target/release/chainjump-network-prover evm-verify \
  artifacts/chainjump-program artifacts/chainjump-program.vkey \
  evidence/current-network-proof/proof.bin

ETHEREUM_MAINNET_RPC_URL='<trusted-Ethereum-mainnet-RPC>' \
ETHEREUM_MAINNET_FORK_BLOCK=25920368 \
forge test --match-contract SP1GatewayForkTest --threads 1 -vv
```

Repeat with an independent provider. Omit the optional fork-block variable to
test against the provider's current head. Use explicit `--threads 1` for the
complete Foundry suite because deployment-script tests mutate process-wide
environment variables. `SHA256SUMS` covers every retained file except itself.
The preceding v0.4 proof bundle remains byte-for-byte intact under
[`../v0.4-network-proof`](../v0.4-network-proof/README.md).
