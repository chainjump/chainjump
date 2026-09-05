# Replacement-refund gas derivation

This derivation applies only to the runtime produced by this repository's
pinned build:

- Solidity `0.8.35`
- via-IR compilation with 10,000 optimizer runs
- `evm_version = "prague"`
- metadata and CBOR disabled

Changing any of those inputs, the contract source, or the supported EVM gas
schedule requires a fresh derivation and deployment.

## Generated refund sequence

The unlinked deployed bytecode is 6,224 bytes and has Keccak-256 digest:

```text
0x38d317a534806aa2514beee0dcfedc0a7b412a272148c5bb33d2d672f6bf253b
```

The source uses an ordinary low-level Solidity call:

```solidity
payable(oldSolver).call{
    value: bond,
    gas: BID_REFUND_GAS
}("");
```

The relevant compiler output is:

```text
00000aa7: GAS
00000aa8: PUSH3 0x0186a0       # 100,000
00000aac: DUP2
00000aad: LT
00000aae: PUSH2 0x0ad3
00000ab1: JUMPI
00000ab2: POP
00000ab3: PUSH0
00000ab4: DUP1
00000ab5: DUP1
00000ab6: PUSH2 0x0a73        # leader-update continuation
00000ab9: SWAP7
00000aba: SWAP6
00000abb: SWAP5
00000abc: DUP2
00000abd: SWAP5
00000abe: PUSH2 0x2710        # requested child gas = 10,000
00000ac1: CALL
00000ac2: POP                 # ignore success
00000ac3: PUSH2 0x0aca
00000ac6: PUSH2 0x16f2        # collect bounded return data
00000ac9: JUMP

000016f2: JUMPDEST
000016f3: RETURNDATASIZE
...
0000171a: RETURNDATACOPY
```

Constructor immutables change bytes elsewhere in deployed runtime, so a final
deployment manifest must record the actual on-chain runtime hash. The test
suite exercises successful, reverting, gas-burning, and large-return
recipients rather than pinning a source-level operation to one opcode string.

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

Unlike the former zero-output call, the high-level Solidity form collects
return data. That data is still bounded by the child's fixed gas allowance. As
a conservative limit, give the child both the requested 10,000 gas and the
entire 2,300-gas value-transfer stipend. Even if it spent all 12,300 gas only
on EVM memory expansion, it could not reach 1,858 32-byte words. Expanding the
parent to that size, copying it, and running the allocator path costs less than
19,000 gas under the Prague memory and copy schedule.

The exact post-call path has one warm packed nonzero-to-nonzero leader `SSTORE`,
one warm `SLOAD`, a 32-byte `LOG3`, and the warm dirty guard reset. Including all
stack, jump, memory, and return-path instructions, a conservative 7,000-gas
upper bound covers that path. Therefore:

```text
minimum remaining margin = 51,047 - 19,000 - 7,000 = 25,047 gas
```

This is a one-sided safety bound. Gas refunds are not counted, recipient
accounts are assumed cold and dead where that maximizes cost, and return-data
handling is charged even though ordinary ETH receivers return no data.

The derivation uses the finalized rules in
[EIP-150](https://eips.ethereum.org/EIPS/eip-150),
[EIP-2929](https://eips.ethereum.org/EIPS/eip-2929), and
[EIP-2200](https://eips.ethereum.org/EIPS/eip-2200).
