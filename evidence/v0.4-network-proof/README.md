# Current Chainjump mainnet proof evidence

On 2026-08-27, the exact retained Chainjump parent ELF was executed with the
public synthetic difficulty-one fixture and proven through the Succinct Prover
Network mainnet auction. SP1 6.3.1 verified the returned Groth16 proof locally.
Two independent read-only Ethereum-mainnet RPC providers then accepted the
exact vkey, journal, and proof at the canonical Groth16 gateway. No Ethereum
transaction was signed or broadcast.

This is release evidence for the current program identity. The isolated
requester that produced it is testing-only tooling and plays no role in the
Chainjump protocol or production solver.

## Fulfilled request

```text
request ID:       0xf09870e6071c33d089d712c49fc8f90f13565842aa44d3526c880c5b08712beb
requester:        0x19861D4DF321BC5962C15A3f8d7CA33dF3476af4
date:             2026-08-27 UTC
mode:             Groth16
strategy:         mainnet auction
SDK version:      SP1 6.3.1
```

The request is public at the [Succinct Prover Network
Explorer](https://explorer.succinct.xyz/request/0xf09870e6071c33d089d712c49fc8f90f13565842aa44d3526c880c5b08712beb).

## Program and execution

```text
ELF SHA-256:      f18cd4835a3e14bfc5152d9750091600c1919f8ef0d2ba93a08d3d9ff0d2024f
ELF bytes:        420,624
EVM program vkey: 0x001eca13e2d00c9ce40de0137530f493c855e9af202cb22ee6b1f4da52a6006f
network VK hash:  0x0f6509f13403273901bc026e530f493c42af4d7900b2c8bb4d63e9b452a6006f
private input:    1,038 bytes
public journal:   320 bytes
cycles:           6,467,335,910
PGU:              7,818,179,563
```

SP1 represents the same verifying key with two identifiers. Ethereum uses the
BN254-compressed program vkey; Succinct registration and signed proof requests
use the native eight-word network hash. Both were independently derived from
the ELF and checked before the request was signed.

The complete metered local execution and the network execution reported the
same exact cycle and PGU counts. The network journal exactly matched the fixed
320-byte local result, whose decoded-byte SHA-256 is
`f4787ca5fc661e9af45e7f899c2f3b745561daefb7f1e26464ea6e326a5fa6a4`.

## Cost

```text
balance before:          39.046965468800847946 PROVE
base fee:                 0.447761 PROVE
signed max price:         850,000,000 PROVE wei/PGU
signed worst-case cost:   8.947761 PROVE
operator total-cost cap: 10 PROVE
balance after:            38.599204460982668383 PROVE
observed balance delta:    0.447761007818179563 PROVE
```

The exact balance delta minus the base fee is 7,818,179,563 PROVE wei. Dividing
that by the exact measured PGU gives an inferred clearing price of 1 PROVE wei
per PGU. The observed delta is therefore exactly `base_fee + PGU * 1 wei`.

## Verification

- The requester rejected any journal other than the exact fixed 320 bytes and
  passed SP1 6.3.1 local Groth16 verification.
- Read-only `eth_call` verification passed on chain ID 1 through both PublicNode
  and dRPC at gateway `0x397A5f7f3dBd538f23DE225B51f532c34448dA9B`.
- The current-proof Foundry fork regressions passed through both providers. They
  repeated direct gateway acceptance and exercised the production contract's
  complete create, bid, current-proof settlement, txid-consumption, cleanup,
  and payout path in an ephemeral fork deployment.
- `proof-evm.hex` is 356 decoded bytes and starts with the pinned Groth16 route
  selector `0x4388a21c`.

## Retained files

`proof.bin` is the SDK proof-with-public-values serialization.
`proof-evm.hex` is the verifier-ready proof, and `public-values.hex` is its exact
journal. `SHA256SUMS` covers every retained evidence file except itself.
