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

The unlinked deployed bytecode is 6,369 bytes and has Keccak-256 digest:

```text
0xca20326b75c9b3af6059540ed933d49742468da924a1eca5484182e8e2ca9753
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
0000055f: GAS
00000560: PUSH3 0x0186a0       # 100,000
00000564: DUP2
00000565: LT
00000566: PUSH2 0x058b
00000569: JUMPI
0000056a: POP
0000056b: DUP7
0000056c: DUP1
0000056d: DUP1
0000056e: PUSH2 0x052a        # leader-update continuation
00000571: SWAP7
00000572: SWAP6
00000573: SWAP5
00000574: DUP2
00000575: SWAP5
00000576: PUSH2 0x2710        # requested child gas = 10,000
00000579: CALL
0000057a: POP                 # ignore success
0000057b: PUSH2 0x0582
0000057e: PUSH2 0x1801        # collect bounded return data
00000581: JUMP

00001801: JUMPDEST
00001802: RETURNDATASIZE
...
00001829: RETURNDATACOPY
```

Constructor immutables change bytes elsewhere in deployed runtime, so a final
deployment manifest must record the actual on-chain runtime hash. The test
suite exercises successful, reverting, gas-burning, and large-return
recipients rather than pinning a source-level operation to one opcode string.

## Lower bound

Let `g0 = 100,000`, the value returned by `GAS` at the threshold. The operations
from that value through the instruction immediately before `CALL` cost 54 gas.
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
100,000 - 54 - 36,600 = 63,346
```

EIP-150 permits forwarding:

```text
63,346 - floor(63,346 / 64) = 62,357 gas
```

This is far above the requested 10,000 gas, so the request cannot be truncated.
For additional conservatism, reserve the requested 10,000 plus the entire 2,300
value-transfer stipend as if both were charged against the parent reserve. That
leaves at least 51,046 gas after a maximally consuming child.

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
minimum remaining margin = 51,046 - 19,000 - 7,000 = 25,046 gas
```

This is a one-sided safety bound. Gas refunds are not counted, recipient
accounts are assumed cold and dead where that maximizes cost, and return-data
handling is charged even though ordinary ETH receivers return no data.

The derivation uses the finalized rules in
[EIP-150](https://eips.ethereum.org/EIPS/eip-150),
[EIP-2929](https://eips.ethereum.org/EIPS/eip-2929), and
[EIP-2200](https://eips.ethereum.org/EIPS/eip-2200).
