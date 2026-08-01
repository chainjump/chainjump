# Replacement-refund gas derivation

This derivation applies only to the runtime produced by this repository's
pinned build:

- Solidity `0.8.35`
- via-IR compilation with 10,000 optimizer runs
- `evm_version = "prague"`
- metadata and CBOR disabled

Changing any of those inputs, the contract source, or the supported EVM gas
schedule requires a fresh derivation and deployment.

## Pinned refund sequence

The unlinked deployed bytecode is 5,931 bytes and has Keccak-256 digest:

```text
0xec6945a295ba34313b020ed98bb85997369c36ed8ec3ac4fb9cf173194ff3233
```

The relevant disassembly is:

```text
0000054a: JUMPDEST
0000054b: GAS
0000054c: PUSH3 0x0186a0       # 100,000
00000550: DUP2
00000551: LT
00000552: PUSH2 0x056e
00000555: JUMPI
00000556: POP
00000557: PUSH0               # output size = 0
00000558: DUP1                # output offset = 0
00000559: DUP1                # input size = 0
0000055a: PUSH2 0x0517        # input offset / continuation value
0000055d: SWAP7
0000055e: SWAP6
0000055f: SWAP5
00000560: DUP2
00000561: SWAP5
00000562: PUSH2 0x2710        # requested child gas = 10,000
00000565: CALL
00000566: POP                 # ignore success; copy no return data
00000567: SWAP1
00000568: SWAP2
00000569: DUP6
0000056a: PUSH2 0x04a0
0000056d: JUMP                # leader update, event, guard cleanup
```

`testPinnedRefundBytecodeShape` makes this sequence a build regression test.
Constructor immutables change bytes elsewhere in deployed runtime, so a final
deployment manifest must additionally record the actual on-chain runtime hash.

## Lower bound

Let `g0 = 100,000`, the value returned by `GAS` at the threshold. The operations
from that value through the instruction immediately before `CALL` cost 53 gas.
The maximum supported Prague call envelope is:

```text
cold CALL account access       2,600
nonzero-value transfer         9,000
creation of a dead recipient  25,000
                              ------
                              36,600 gas
```

The cold-account charge is applied before the 63/64 calculation. Thus the gas
available to EIP-150 is at least:

```text
100,000 - 53 - 36,600 = 63,347
```

EIP-150 permits forwarding:

```text
63,347 - floor(63,347 / 64) = 62,358 gas
```

This is far above the requested 10,000 gas, so the request cannot be truncated.
For additional conservatism, reserve the requested 10,000 plus the entire 2,300
value-transfer stipend as if both were charged against the parent reserve. That
leaves at least 51,047 gas after a maximally consuming child.

The exact post-call path has one warm packed nonzero-to-nonzero leader `SSTORE`,
one warm `SLOAD`, a 32-byte `LOG3`, and the warm dirty guard reset. Including all
stack, jump, memory, and return-path instructions, a conservative 7,000-gas
upper bound covers that path. Therefore:

```text
minimum remaining margin = 51,047 - 7,000 = 44,047 gas
```

This is a one-sided safety bound. Gas refunds are not counted, recipient
accounts are assumed cold and dead where that maximizes cost, and adversarial
return data is irrelevant because the `CALL` has zero output size and no
`RETURNDATACOPY` follows it.

The derivation uses the finalized rules in
[EIP-150](https://eips.ethereum.org/EIPS/eip-150),
[EIP-2929](https://eips.ethereum.org/EIPS/eip-2929), and
[EIP-2200](https://eips.ethereum.org/EIPS/eip-2200).
