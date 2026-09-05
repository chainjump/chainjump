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

The unlinked deployed bytecode is 6,259 bytes and has Keccak-256 digest:

```text
0xe21a02a2fa88f6b3208c3d043b3ee3be0f531ba180d927c4ec45bbb42f5d1f13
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
00000a2a: GAS
00000a2b: PUSH3 0x0186a0       # 100,000
00000a2f: DUP2
00000a30: LT
00000a31: PUSH2 0x0a56
00000a34: JUMPI
00000a35: POP
00000a36: PUSH0
00000a37: DUP1
00000a38: DUP1
00000a39: PUSH2 0x09f6        # leader-update continuation
00000a3c: SWAP7
00000a3d: SWAP6
00000a3e: SWAP5
00000a3f: DUP2
00000a40: SWAP5
00000a41: PUSH2 0x2710        # requested child gas = 10,000
00000a44: CALL
00000a45: POP                 # ignore success
00000a46: PUSH2 0x0a4d
00000a49: PUSH2 0x1675        # collect bounded return data
00000a4c: JUMP

00001675: JUMPDEST
00001676: RETURNDATASIZE
...
0000169d: RETURNDATACOPY
```

The recipient-bound nullifier changes settlement code and shifts these bytecode
offsets. The refund sequence retains the same operations, so the 53-gas
pre-CALL cost and conservative bounds below remain valid. The replacement,
return-data, and cleanup regressions pass against this runtime.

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
