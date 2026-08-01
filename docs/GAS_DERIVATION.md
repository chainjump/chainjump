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

The unlinked deployed bytecode is 5,479 bytes and has Keccak-256 digest:

```text
0xa8fdf280f1eab57c8d9ca6d236378548acdbb0ac07d04e28b08aa8fcfa0757b1
```

The relevant disassembly is:

```text
000004cd: JUMPDEST
000004ce: GAS
000004cf: PUSH3 0x0186a0       # 100,000
000004d3: DUP2
000004d4: LT
000004d5: PUSH2 0x04f1
000004d8: JUMPI
000004d9: POP
000004da: PUSH0               # output size = 0
000004db: DUP1                # output offset = 0
000004dc: DUP1                # input size = 0
000004dd: PUSH2 0x049a        # input offset / continuation value
000004e0: SWAP7
000004e1: SWAP6
000004e2: SWAP5
000004e3: DUP2
000004e4: SWAP5
000004e5: PUSH2 0x2710        # requested child gas = 10,000
000004e8: CALL
000004e9: POP                 # ignore success; copy no return data
000004ea: SWAP1
000004eb: SWAP2
000004ec: DUP6
000004ed: PUSH2 0x0423
000004f0: JUMP                # leader update, event, guard cleanup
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
