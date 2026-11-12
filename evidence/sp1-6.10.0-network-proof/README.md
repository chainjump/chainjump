# SP1 6.10.0 release proof — 2026-11-12

The current 265,464-byte guest has one fulfilled Groth16 request:
[`0x3788794b0bb312dc85115aa46cb74f5f9a1a65204dab1266081d0b4d9574572f`](https://explorer.succinct.xyz/request/0x3788794b0bb312dc85115aa46cb74f5f9a1a65204dab1266081d0b4d9574572f).
Alan 1 fulfilled it in 219 seconds. The local and network executions both used
6,504,527,758 cycles and 7,877,040,142 PGU, with the exact 352-byte journal.

- ELF SHA-256: `32c40b4af7818afbe7d4be7c95b4814ee86b816bf065179c8eb53c12c08f2ec2`.
- Ethereum program vkey: `0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796`.
- Network VK hash: `0x34a2db1155acd42d2d3940e75d722f3943e04fbd280842b35717eb24458d0796`.
- SP1 6.10.0 locally verified the downloaded proof. The EVM proof uses route
  `0x4388a21c`; the SDK/guest and circuit-route versions are distinct.
- Both configured Chainstack endpoints accepted the proof at finalized block
  26,395,438 and rejected the historical vkey, changed output key, changed proof,
  and empty proof. All six production-settlement/historical fork tests passed
  through each endpoint without skips.
- The 9-PROVE operator cap bounded a signed maximum cost of 8.529553 PROVE.
  The observed debit was 2.24127223266 PROVE; settlement was UNSETTLED at capture.

`reproduction.json` records the clean, locked Docker build that reproduced the
retained ELF byte-for-byte. `prover-status.json` records the six configured
provers' whitelist and suspension status before requesting the proof.
`network-receipt.json`, `cost-summary.json`, and `evm-verification.json` retain
the sanitized observations. `SHA256SUMS` covers every public file in this bundle.

This bundle uses public synthetic fixture data. It contains no requester key,
signed request, credential, artifact-access URL, or private live-swap witness.
No Ethereum or Monero transaction was signed by these checks. Two Chainstack
endpoints do not establish independent provider infrastructure or transaction
privacy. This proof gate is separate from deployment and the integrated live suite.

The September SP1 6.3.1 bundle remains unchanged under `../current-network-proof/`.
