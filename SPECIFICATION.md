# ETH-to-XMR Bonded Intent Swap Protocol

**Status:** research specification, version 0.5\
**Direction:** ETH on an EVM chain to XMR on Monero\
**Settlement:** one combined SP1 proof\
**Security model:** a chosen-key RandomX target hit with assumed one-block Monero inclusion, not a Monero light client

## 1. Protocol in one page

A user irrevocably escrows ETH and opens a brief auction. Solvers compete by offering more XMR. Only the current best bidder has a bond locked. When the auction ends, its best quote wins automatically; neither the user nor the solver performs a finalization or acceptance transaction.

In the intended honest flow, the winning solver sends an ordinary Monero transaction to the user's address. It then asks a remote prover for one fixed-program proof showing that:

1. The payment transaction is canonical version 2 with `unlock_time == 0`, and Monero outgoing-payment-proof equations authenticate one output to the awarded recipient whose amount is at least the winning quote.
2. The resulting transaction ID is included in a Monero-format `payment_block` at or above the intent's minimum payment-block height.
3. Pinned version-16 hashing-blob commitment links commit `payment_block` into `work_block`, the block whose RandomX output is checked.
4. Complete RandomX evaluation of `work_block` under one consistently used, otherwise unconstrained key satisfies the user's required difficulty.

The solver submits the proof, its proof-bound transaction ID, and its authenticated selected output key to EVM. A valid proof accepted before `deadline_timestamp` and a successful ETH payout atomically settle the swap and send the escrowed ETH and bond directly to the winner. Once the deadline timestamp is reached, successful expiration atomically sends both amounts directly to the user. A rejected terminal transfer reverts its entire transition and remains retryable. No withdrawal step exists.

```text
fund ETH
   -> short highest-XMR auction
   -> automatic award
   -> ordinary Monero payment (honest flow)
   -> valid proof + accepted payout: send ETH + bond to winner
      timeout + accepted refund:     send ETH + bond to user
```

The certificate does not prove that `payment_block` or `work_block` belongs to Monero's canonical chain, that the RandomX key is Monero's actual epoch key, or that the payment transaction passes all Monero consensus checks. It proves a narrower statement: a payment-shaped transaction and its inclusion commitment are covered by a chosen-key RandomX target hit. The protocol remains explicitly not a Monero light client; its security and economic analysis combines this narrower certificate with the external scope assumptions stated in Section 9, including the assumed one-block-inclusion consequence of sufficient work.

## 2. Terms and deployment constants

### 2.1 Intent terms

The user supplies only:

```text
recipient_address   supported 95-character Monero address
min_xmr_amount      unsigned atomic units
min_payment_height
randomx_difficulty
settlement_window_seconds   elapsed EVM timestamp seconds
eth_principal       msg.value, in wei
```

The contract requires a 95-byte `recipient_address` and positive `eth_principal`, `min_xmr_amount`, `min_payment_height`, and `randomx_difficulty`. It requires `MIN_SETTLEMENT_WINDOW_SECONDS <= settlement_window_seconds <= MAX_SETTLEMENT_WINDOW_SECONDS`. The XMR amount and height fit `uint64`, difficulty fits `uint128`, and the settlement window in seconds fits `uint32`. The auction-end and deadline timestamps are `uint256`. Solidity's checked arithmetic applies to the direct bond, counter, payout, and timestamp calculations. The guest, rather than Solidity, validates the address. A supported recipient is exactly a mainnet standard address or subaddress with valid Base58 and checksum, canonical spend- and view-key encodings, both keys in the prime-order subgroup, and neither key equal to the identity point. Contract acceptance of 95 bytes does not establish any of those properties.

The XMR amount and height use `uint64` because Monero represents those domains as unsigned 64-bit values and the Rust predicate processes them as `u64`. Matching the domains avoids a second guest-side range check or a wider integer representation. The auction and deadline never enter the Rust guest, so they use the EVM's native `uint256` without narrowing. Standard ABI fields occupy 32-byte slots regardless of the integer width.

The solver bond is native ETH and is not another user parameter:

```text
solver_bond = eth_principal * BOND_BPS / 10_000
```

`BOND_BPS` is one positive immutable deployment-wide percentage. The contract evaluates the multiplication and floor division directly with Solidity's checked arithmetic wherever the bond is needed. A sufficiently small principal can therefore produce a zero bond.

At signing time, a conforming browser obtains the current Monero tip from several independent endpoints and sets `min_payment_height` to one greater than the highest observed tip block height. The user signs and explicitly approves that exact integer; the UI does not offer a lower or manually overridden value. This client rule is security-relevant but cannot be verified by the EVM contract. Solvers compare the signed floor with their own current Monero view before bidding and reject a stale or excessive value.

Before placing any bid, a conforming solver MUST independently validate the complete intent. For the recipient specifically, it MUST run validation semantically identical to the fixed guest: exact 95-character Base58 decoding, checksum and configured-network prefix, standard-address or subaddress type, canonical spend- and view-key encodings, prime-order subgroup membership for both keys, and rejection of either identity point. Success from Monero wallet RPC `validate_address`, or from another general Monero address parser, is not sufficient because those interfaces accept a broader address language. If any guest-compatible address check fails, the solver MUST reject the intent and MUST NOT bid; checking only after winning or paying is too late to protect its payment and bond.

The deployment-candidate solver also rejects a recipient equal to its account-zero wallet primary address before bidding. The official wallet returns account-zero change to that address, so its exact transaction-proof amount would include both the intended payment and change rather than equal the winning quote. This is a solver compatibility restriction, not a contract or guest address rule; it does not apply to a recipient subaddress because account-zero change remains separate at the primary address.

The same preflight includes checking that the minimum and proposed XMR amounts are supported and economically feasible; comparing `min_payment_height` with the solver's Monero view; and determining that the selected difficulty, link limit, settlement window in seconds, proving latency, and EVM inclusion latency admit a viable settlement strategy. The solver MUST also use a bidding address compatible with the fixed-gas replacement-refund policy if it wants a replacement refund to succeed. Contract acceptance of an intent is not a representation that the intent is provable or economically feasible. A solver that skips or fails this preflight bears the resulting default or refund-forfeiture risk.

The recipient may be a reused address. A fresh subaddress may be recommended for privacy, but it is not a protocol safety requirement.

### 2.2 Immutable deployment constants

One deployment fixes:

- the SP1 verification key and guest program;
- the EVM chain and settlement contract;
- the Monero network and supported address/transaction/block formats;
- Monero block major version 16;
- `BOND_BPS`;
- `AUCTION_SECONDS`;
- `MIN_SETTLEMENT_WINDOW_SECONDS`;
- `MAX_SETTLEMENT_WINDOW_SECONDS`;
- `MAX_BLOCK_LINKS`;
- `BID_REFUND_GAS = 10_000`; and
- `MIN_GAS_BEFORE_REFUND`, derived for the pinned contract bytecode and supported EVM revision as specified in Section 4.5.

`BOND_BPS > 0`, `0 < AUCTION_SECONDS <= type(uint32).max`, and `0 < MIN_SETTLEMENT_WINDOW_SECONDS <= MAX_SETTLEMENT_WINDOW_SECONDS <= type(uint32).max` are deployment invariants. The duration constants are denominated in EVM timestamp seconds. None is selected per swap. There is no active-intent administrator, oracle, checkpoint publisher, RandomX-key provider, cache provider, or price feed.

### 2.3 Swap identifier

The contract increments one counter and derives:

```text
swap_id = keccak256(abi.encode(
    block.chainid,
    address(this),
    intent_counter
))
```

The chain and contract domain prevent byte-for-byte proof reuse across deployments. They do not prevent a transaction-key holder from producing a new domain-bound proof.

## 3. Minimal contract state

The only live per-swap record is:

```text
LiveSwap {
    user
    recipient_address
    eth_principal
    best_solver
    best_xmr_amount
    min_payment_height
    randomx_difficulty
    auction_end_timestamp
    deadline_timestamp
}
```

`auction_end_timestamp` and `deadline_timestamp` are `uint256` EVM timestamp-second values. The corresponding `IntentCreated` event fields are also `uint256`, and creation stores the checked timestamp additions directly without narrowing.

`solver_bond` is neither stored nor exposed through a helper function: each bond use directly multiplies `eth_principal` by immutable `BOND_BPS` and divides by 10,000.

The mapping key is `swap_id`; the ID is not duplicated in the record. Creation initializes:

```text
best_solver           = address(0)
best_xmr_amount       = min_xmr_amount - 1
auction_end_timestamp = block.timestamp + AUCTION_SECONDS
deadline_timestamp    = auction_end_timestamp + settlement_window_seconds
```

The auction occupies the half-open EVM timestamp interval from intent creation through `auction_end_timestamp`, excluding the endpoint. The settlement interval is exactly `[auction_end_timestamp, deadline_timestamp)`, so its length is `settlement_window_seconds` on the EVM timestamp clock. If the chain produces no block during part of an interval, no transaction can execute then; the first executable expiration may therefore occur after the nominal wall-clock deadline, but never becomes valid under the contract before `block.timestamp >= deadline_timestamp`.

Initializing `best_xmr_amount` this way eliminates stored `min_xmr_amount`: the rule `bid_xmr_amount > best_xmr_amount` accepts the first bid exactly when it meets the user's minimum.

Global state is limited to:

```text
intent_counter
mapping(swap_id => LiveSwap) live_swaps
mapping(bytes32 txid => bool) used_txid
mapping(bytes32 recipient_output_nullifier => bool) used_output_key
reentrancy_status
```

`reentrancy_status` implements one contract-wide `nonReentrant` guard shared by every state-mutating external entry point.

Every function that accepts an existing `swap_id` first requires `live_swaps[swap_id].user != address(0)`. There is no terminal enum or stored award. A terminal transition deletes `live_swaps[swap_id]`; missing and terminal IDs are rejected identically.

The accounting invariant is:

```text
contract ETH balance >=
    sum(live principals) +
    sum(live leader bonds)
```

A live leader bond exists exactly when `best_solver != address(0)`. Forced ETH and deliberately forfeited replacement refunds can make the inequality strict. Such surplus is unallocated and has no recovery path. A failed settlement or expiration transfer reverts its entire transaction and therefore does not create terminal surplus.

The minimum historical events are:

```text
IntentCreated(swap_id, user, recipient_address, eth_principal,
              min_xmr_amount, min_payment_height, randomx_difficulty,
              auction_end_timestamp, deadline_timestamp)
BestBidChanged(swap_id, best_solver, bid_xmr_amount)
SwapSettled(swap_id, txid)
SwapExpired(swap_id)
```

Earlier events distinguish no-bid expiration from solver default and preserve the deleted swap's terms and last bidder.

## 4. Auction and contract transitions

### 4.1 Auction

The auction is open and ascending in XMR amount. A call is conceptually:

```text
placeBid(swap_id, uint64 bid_xmr_amount)
```

It is valid only while `block.timestamp < auction_end_timestamp` and `bid_xmr_amount > best_xmr_amount`.

- Every bidder supplies exactly `solver_bond` in ETH.
- Replacement attempts to return the previous solver's bond directly with the fixed-gas procedure in Section 4.5; a first bid returns nothing.
- A leading solver may raise its own quote through the same path: it supplies one bond and the contract makes the same fixed-gas attempt to return its previous bond before recording the higher quote.

On replacement, the contract performs every validity check, makes the previous leader's fixed-gas bond-return attempt, and only then records and emits the new leader and quote. A failed properly funded attempt is ignored and constitutes deliberate forfeiture by the previous leader. The shared reentrancy guard prevents the callback from entering any state-mutating function. If any operation after a successful refund fails, EVM transaction atomicity reverts the refund as well as the bid change.

Once `block.timestamp >= auction_end_timestamp`, `best_solver` and `best_xmr_amount` are the immutable award. No finalization transaction is required. There is no stored losing-bid list, fallback winner, or auction extension. Ordinary EVM ordering still permits sniping or censorship, and block producers may select any timestamp permitted by the configured EVM chain, but neither can create an unbonded winner.

### 4.2 Four-function interface

The complete conceptual interface is:

```text
createIntent(params) payable -> swap_id
placeBid(swap_id, uint64 bid_xmr_amount) payable
settle(swap_id, txid, output_key, proof)
expire(swap_id)
```

These are the four external functions, and all four use the same `nonReentrant` guard. The transfer procedures below are internal logic, not additional contract entry points. There is no cancellation, auction finalization, award acceptance, payment notice, proof request, receipt, grace period, extension, dispute, or administrator resolution.

### 4.3 Success

Anyone may call `settle`; the ETH recipient is always the recorded winner. The call requires:

```text
best_solver != address(0)
auction_end_timestamp <= block.timestamp < deadline_timestamp
used_txid[txid] == false
recipient_output_nullifier = keccak256(abi.encode(recipient_address, output_key))
used_output_key[recipient_output_nullifier] == false
valid proof for the exact contract-reconstructed public values
```

After proof verification, the contract caches `best_solver` and `eth_principal`, computes the payout with the direct bond expression, applies the state transition, and then requires the direct transfer to succeed:

```text
used_txid[txid] = true
used_output_key[recipient_output_nullifier] = true
delete live_swaps[swap_id]
emit SwapSettled(swap_id, txid)
send_eth_exact(cached_winner, cached_eth_principal + cached_solver_bond)
```

The `settle` caller cannot redirect the transfer. Permissionless submission therefore permits an ordinary relayer without a relayer role or signature. If the transfer or later guard cleanup fails, the transfer, event, deletion, and both nullifier writes all revert; the swap, transaction ID, and output key remain available for another settlement attempt while `block.timestamp < deadline_timestamp`.

### 4.4 No bid or solver default

One function handles both objective expiration cases:

```text
expire(swap_id):
    require live swap exists
    cache user and eth_principal
    payout = eth_principal
    if best_solver == address(0):
        require block.timestamp >= auction_end_timestamp
    else:
        require block.timestamp >= deadline_timestamp
        payout += eth_principal * BOND_BPS / 10_000
    delete swap
    emit SwapExpired(swap_id)
    send_eth_exact(cached_user, payout)
```

If the exact transfer fails, the event and deletion revert with it. The swap remains live and `expire` remains retryable; a successful expiration always pays the user in the same transaction.

There is no fallback to a displaced bidder: its quote is stale and its bond-return attempt has already occurred.

The boundary is deliberate:

```text
settlement valid while:  auction_end_timestamp <= block.timestamp < deadline_timestamp
default valid starting: block.timestamp >= deadline_timestamp
```

There is no overlap or uncovered timestamp between settlement and winner-default expiration. All timestamp derivation uses checked arithmetic. The verifier is immutable and called with `staticcall`.

### 4.5 Direct ETH transfers

Every state-mutating external entry point uses one shared `nonReentrant` guard. A callback during any ETH transfer therefore cannot enter `createIntent`, `placeBid`, `settle`, or `expire`. Settlement and expiration follow checks-effects-interactions. Bid replacement deliberately places one bounded interaction between its checks and effects; the guard and transaction atomicity make that ordering safe.

#### 4.5.1 Bid-replacement refund

After all bid checks and before changing the leader, `placeBid` applies this conceptual sequence:

```text
old_solver = swap.best_solver

if old_solver != address(0):
    require gasleft() >= MIN_GAS_BEFORE_REFUND
    payable(old_solver).call{
        value: solver_bond,
        gas: BID_REFUND_GAS
    }("")
    ignore the call result

swap.best_solver = msg.sender
swap.best_xmr_amount = bid_xmr_amount
emit BestBidChanged(swap_id, msg.sender, bid_xmr_amount)
```

`BID_REFUND_GAS` is exactly `10_000` at the Solidity call site. It is a compatibility policy, not a claim that every contract can receive ETH within that allowance. A previous bidder whose callback reverts, exhausts that allowance, or otherwise returns failure after the guaranteed attempt forfeits the refund. Ignoring this failure is necessary so a rejecting incumbent cannot veto every higher bid. No credit or later claim is created.

The refund attempt deliberately precedes the bid update. Together with the immediately preceding `MIN_GAS_BEFORE_REFUND` check, this ensures that a successful replacement offered the incumbent the full fixed gas allowance: an under-gassed caller reverts before the attempt, while any parent out-of-gas failure after a successful refund reverts both the refund and the bid change. Only failure within a properly funded recipient call is ignored.

The caller must not be able to make the refund fail by starving the parent call. Immediately before the refund, `MIN_GAS_BEFORE_REFUND` must conservatively guarantee all of the following for the pinned bytecode and supported EVM gas schedule:

1. all compiler-generated operations between the check and `CALL`, plus the maximum applicable `CALL` base, cold-account, nonzero-value, and account-creation charges;
2. enough remaining gas that EIP-150's all-but-one-64th rule cannot reduce the requested `BID_REFUND_GAS` allowance; and
3. after worst-case consumption of the refund allowance and any value-transfer stipend or compiler-generated return-data handling in the pinned bytecode, enough gas for both storage writes, the event, the `nonReentrant` cleanup, and the fixed return path.

The threshold is not estimated per transaction or supplied by a user. It is a constant derived from the deployed compiler output. A compiler, optimizer, bytecode, supported recipient-account state, or EVM gas-schedule change requires re-derivation and a new compatible deployment. The high-level `payable(old_solver).call{...}("")` form collects return data even though Solidity discards the call result; `BID_REFUND_GAS` bounds how much data the recipient can construct, and the threshold reserves the corresponding parent-side copy cost. Deployment review inspects the generated bytecode for this property.

The atomic outcomes are:

- If the refund and later bid update succeed, the old bidder is refunded and replaced.
- If the properly funded refund attempt fails, the old bidder forfeits the refund and is replaced.
- If the refund succeeds but any later operation fails, the entire transaction, including the refund, reverts and the old bidder remains leader.
- If the caller supplies less than `MIN_GAS_BEFORE_REFUND`, the transaction reverts before the refund attempt and the old bidder remains leader.

#### 4.5.2 Settlement and expiration transfers

Terminal transfers are exact-or-revert and forward the normally available gas:

```text
send_eth_exact(recipient, amount):
    (bool success, ) = payable(recipient).call{value: amount}("")
    if success == false:
        revert EthTransferFailed()
```

`settle` and `expire` apply their storage effects and emit their event before calling `send_eth_exact`. A failed call, parent out-of-gas condition, or failure during `nonReentrant` cleanup reverts every effect, event, and ETH movement in that transaction. No special outer-gas check is needed for these paths because an under-gassed call cannot commit a terminal transition. Consequently, no successful terminal transition can strand its associated payout. A recipient that always rejects ETH can prevent its own terminal transfer from completing: a rejecting winner cannot settle and eventually becomes subject to expiration, while a rejecting user cannot complete expiration. The state and funds remain live and retryable rather than being silently forfeited.

The resulting transfer invariants are:

```text
successful replacement => new bidder recorded and old bidder refunded or deliberately forfeited
successful settlement  => swap deleted, txid and recipient/output pair consumed, and winner paid
successful expiration  => swap deleted and user paid
```

The replacement refund is the only ETH-transfer result that the protocol ignores.

## 5. Fixed proof interface

### 5.1 Public values

The guest commits exactly these values:

```text
swap_id
recipient_address
winning_xmr_amount
min_payment_height
randomx_difficulty
txid
output_key
```

The sole wire encoding is standard Solidity ABI:

```solidity
abi.encode(
    bytes32 swap_id,
    bytes recipient_address_ascii,
    uint64 winning_xmr_amount,
    uint64 min_payment_height,
    uint128 randomx_difficulty,
    bytes32 txid,
    bytes32 output_key
)
```

`recipient_address_ascii` must contain exactly 95 bytes for a supported standard address or subaddress. Integrated and unknown address forms are rejected. Standard ABI offsets and padding apply; no packed alternative or trailing data is valid.

The contract reconstructs the first five fields from live state. `txid` and `output_key` arrive as calldata only to construct the expected journal; both are trusted only after proof verification. The transaction ID uses Monero's raw transaction-tree byte order, and the output key is the canonical 32-byte compressed point selected and verified by the guest. The journal is exactly 352 bytes.

The user, winning solver, ETH principal, bond, auction history, and deadline timestamp are absent because they do not affect the payment/PoW predicate; the contract enforces their payout and timing effects.

There is no `intent_hash`, `award_digest`, public payment-context digest, program-ID field, public `randomx_key`, public RandomX output, public block ID, proof hash, or hash-derived transaction nullifier.

### 5.2 Payment-proof message

The outgoing proof uses one exact ASCII message:

```text
PAYMENT_PROOF_MESSAGE =
    "ETH-XMR-SWAP/1:" ||
    lowercase_hex_64(swap_id)
```

The hex string has no `0x` prefix. Binding `swap_id` makes the payment authorization unique to this funded intent; it does not prove who controls the transaction key, and sponsored payment is valid. The journal independently binds the remaining terms. The winning solver waits for the auction result to reach the EVM finality assumed by this protocol before paying; the proof does not protect a premature payer against an award-changing reorganization.

The guest reproduces the supported Monero `OutProofV2` prefix exactly:

```text
cn_fast_hash(raw_txid_32_bytes || PAYMENT_PROOF_MESSAGE)
```

### 5.3 Prover flow

The EVM contract never calls a prover.

1. The winner reads the awarded fields from EVM after the award reaches the required EVM finality.
2. It supplies those fields and the witness below to a remote SP1 prover running the fixed guest.
3. It submits the returned proof and proof-bound `txid` to `settle`.
4. The contract reconstructs the expected public values and calls only the fixed verifier.

All stdin may be visible to and retained by the remote prover. Keeping the witness out of the EVM journal saves calldata; it is not a privacy claim.

### 5.4 Minimal witness

The guest consumes exactly one SP1 private-input vector with `read_vec`. It has
no second input path and does not pre-read the vector length through a raw
syscall. The canonical witness decoder rejects empty input, input longer than
100,000,000 bytes, malformed or out-of-bounds lengths, and trailing bytes. All
outer byte lengths and collection counts use little-endian `u32` framing. The
single witness limit is a supported-input and 32-bit-framing safety envelope;
it is not a Monero consensus rule and imposes no smaller transaction-component
or parsed-collection limit. A conforming solver MUST reject an oversized
witness before submitting it to a prover.

The protocol witness contains only:

- the five contract-derived statement fields; the guest derives `txid` and extracts the authenticated `output_key` rather than trusting either as a separate witness field;
- a pruned representation of the payment transaction sufficient to compute its exact version-2 transaction ID: transaction prefix, non-prunable RingCT base, and prunable-part hash;
- one claimed output index and its decoded `OutProofV2` tuple;
- the payment block's miner transaction, the payment transaction's ordinary leaf index, and two independent transaction-tree inclusion paths: one for the miner transaction and one for the payment `txid`;
- the ordered canonical hashing blobs from `payment_block` through `work_block`; and
- one 32-byte `randomx_key`.

Full CLSAG signatures, range proofs, intermediate transactions, full intermediate blocks, block IDs, RandomX cache values, dataset values, scratchpad contents, generated programs, and VM trace rows are not protocol inputs. Cache, dataset items, programs, and VM state are deterministic guest computation derived from `randomx_key`; the proving backend may represent them internally, but the prover cannot supply them as unchecked facts.

The witness does not include the transaction secret key. The solver generates the outgoing payment proof first and supplies only its proof data.

## 6. Combined proof predicate

### 6.1 Payment and amount

The guest parses the pinned current transaction representation canonically, requires the payment transaction to have `version == 2`, `unlock_time == 0`, RingCT type 6 (`RCTTypeBulletproofPlus`), tagged-key outputs, and exactly 16 ring members per input, and computes the exact `txid`. The version, unlock time, output tags, and ring-member counts are part of the authenticated transaction prefix, while the RingCT type is part of the authenticated base. The supplied prunable hash is included exactly where Monero's pruned transaction-ID algorithm commits it; validity of the omitted prunable cryptography is outside the statement.

The transaction prefix and RingCT base contain every transaction output, including unrelated change. The witness selects exactly one recipient `output_index`, which must be in range.

For that output, the guest must:

1. authenticate under `PAYMENT_PROOF_MESSAGE` the exact primary transaction public key or the additional transaction public key selected for `output_index`, rejecting an absent or out-of-range association;
2. apply Monero's exact primary/additional-key and standard-address/subaddress derivation rule for `output_index`;
3. derive the expected one-time output key and require equality with the selected output in the transaction prefix;
4. derive and verify its required view tag;
5. decode canonical mask and amount scalars from the authenticated derivation;
6. reproduce the selected output's exact RingCT commitment;
7. require its decoded amount to be at least `winning_xmr_amount`;
8. commit that exact selected output key in the public journal.

The host decodes Monero's textual Base58 payment proof and supplies only the tuple used for the selected output. It may not omit outputs from the pruned transaction representation. A payment split across multiple outputs to the recipient does not qualify; the solver constructs its ordinary transaction with one recipient output large enough to cover the winning quote.

The guest validates the address Base58 encoding, checksum, and fixed-network prefix. It accepts only mainnet standard addresses and subaddresses and requires both address keys, every parsed transaction public key, and the outgoing-proof shared point to be canonically encoded, prime-order, and nonidentity. This point domain is intentionally narrower than the general address language accepted by Monero wallet RPC. The guest also rejects malformed encodings, unsupported transaction or address versions, noncanonical varints or scalars, and duplicate or ambiguous key fields.

Supported version-2 transactions have the single transaction-level `unlock_time` field and no per-output lock field. Any future guest that accepts another transaction format must require every transaction-level and output-level lock to have that format's default unlocked value; otherwise it must reject the format.

Together these checks authenticate recipient-output derivations and committed amounts and exclude a sender-selected transaction-level lock. They do not validate transaction inputs, CLSAGs, balance, range proofs, fees, key-image state, or general spendability. `unlock_time == 0` does not bypass Monero's ordinary protocol-wide output maturity rules.

### 6.2 Inclusion and height

Monero's block tree has the miner transaction ID at leaf zero and ordinary transaction IDs at subsequent leaves. The guest implements Monero's exact non-Bitcoin `tree_hash` rules.

The guest uses one generic single-leaf inclusion verifier twice. Given a computed leaf hash, leaf index, transaction count, and sibling path, this verifier must reproduce Monero's exact tree shape and return the computed root. The path supplies only sibling hashes; the verifier derives every left/right position and the exact required path length from the index and count, rejects an out-of-range index or malformed path, and consumes the entire path.

Let `payment_tree_root` and `transaction_count` be the values embedded in `hashing_blob(payment_block)`. The guest computes:

```text
miner_root = verify_tree_leaf(
    computed_miner_txid,
    0,
    transaction_count,
    miner_path
)

payment_root = verify_tree_leaf(
    computed_payment_txid,
    payment_transaction_index,
    transaction_count,
    payment_path
)
```

It requires:

```text
0 < payment_transaction_index < transaction_count
miner_root == payment_tree_root
payment_root == payment_tree_root
```

The two calls deliberately verify complete paths independently instead of merging them at their lowest common ancestor. This may repeat a logarithmic number of `cn_fast_hash` operations and sibling hashes, but the cost is negligible beside the unconditional RandomX evaluation and leaves one reusable inclusion-verifier routine to implement and audit.

The miner transaction must use version 2, tagged-key outputs, exactly one `txin_gen`, and a null RingCT signature. The guest extracts `payment_block_height` and requires:

```text
payment_block_height >= min_payment_height
```

No other miner-transaction rule and no other transaction in `payment_block` is checked.

### 6.3 Block links

The guest canonically parses every supplied hashing blob and requires major version 16. Intermediate heights are not authenticated, so their links use the explicit version-16 hashing-blob commitment function below.

For the pinned version-16 block format:

```text
serialized_header(block) =
    varint(major_version) ||
    varint(minor_version) ||
    varint(timestamp) ||
    prev_id[32] ||
    nonce_le[4]

hashing_blob(block) =
    serialized_header(block) ||
    transaction_tree_root[32] ||
    varint(transaction_count)

link_id(block) = cn_fast_hash(
    varint(byte_length(hashing_blob(block))) || hashing_blob(block)
)
```

`link_id` coincides with the ordinary modern Monero block-ID hash formula. The length prefix is part of that formula but not part of the RandomX message. No complete intermediate block or intermediate miner height is proved.

The witness is exactly:

```text
linked_blocks[0] = payment_block
linked_blocks[link_count] = work_block
0 <= link_count <= MAX_BLOCK_LINKS
```

For each adjacent pair, the guest requires:

```text
linked_blocks[index + 1].prev_id == link_id(linked_blocks[index])
```

`work_block = payment_block` is allowed and preferred whenever it qualifies. Intermediate blocks contribute only collision-resistant commitment links. Their heights, transactions, timestamps, and proof of work are not checked. Extra links do not prove confirmations, time, or cumulative work.

### 6.4 RandomX and difficulty

The guest evaluates RandomX unconditionally on the final modern hashing blob:

```text
randomx_output = RandomX(randomx_key, hashing_blob(work_block))
```

`randomx_key` is an existential non-journal witness with no externally expected value. The proof establishes that one consistently used key exists; it does not commit the contract to a unique public key. There is no seed height, seed block, seed path, administrator value, or proof that `randomx_key` is Monero's canonical epoch key.

The guest must execute complete RandomX light mode:

1. derive the full 256 MiB Argon2d cache from `randomx_key`;
2. derive every addressed dataset item from that cache;
3. initialize and update the scratchpad and VM state;
4. generate and execute every program and iteration;
5. enforce integer, AES, memory-address, floating-point, and branch semantics; and
6. enforce every reachable `CFROUND` rounding mode before computing `randomx_output`.

The difficulty check is Monero's exact little-endian multiplication predicate:

```text
output_value = uint256_little_endian(randomx_output)
accept iff output_value * randomx_difficulty <= 2^256 - 1
```

The multiplication must not truncate to 256 bits.

## 7. Replay and duplication

### 7.1 Transaction and output single use

The deployment permits one successful settlement per exact Monero transaction ID and per exact recipient/selected-output-key pair. `settle` computes `recipient_output_nullifier = keccak256(abi.encode(recipient_address, output_key))`, checks and sets `used_txid[txid]` and `used_output_key[recipient_output_nullifier]`, deletes the swap, and fixes the winner's payment before making the exact-or-revert external transfer. If that transfer or any later operation reverts, both nullifier writes and the swap deletion revert too. The public getter `usedOutputKey(bytes32)` accepts this hash, not the raw output key. Its ABI selector is unchanged.

Different funded Monero transactions can contain the same output public key, whose spend produces the same key image. A fresh txid therefore does not establish an additional spendable payment. The output-key nullifier prevents reusing an output already consumed by a successful swap for the same recipient, even under a fresh txid and swap-bound proof. It binds the exact 95 recipient bytes and canonical output key using standard ABI encoding, independently of swap ID and txid. Repeated payments to the same address with distinct output keys remain supported.

Recipient binding prevents a chosen-address grief: an attacker can construct a different recipient whose payment derives another swap's output key and settle it first. A global output-key mapping would then block the original solver. The two recipient/output pairs now have distinct nullifiers. The contract derives the recipient from live state, and the existing public journal authenticates both fields; the guest, witness, and journal need no change.

This protection covers only selected outputs consumed by successful settlements for the same exact recipient in this deployment. Collisions across different recipients and with payments never consumed here, including external payments, unselected outputs, failed or expired swaps, and other deployments, are outside this protocol guarantee. No global Monero output history, output uniqueness, or spent-key-image proof is claimed.

If two live swaps present the same `txid`, EVM ordering lets only the first successful settlement consume it, regardless of recipient. The same rule applies when two distinct txids present one output key for the same recipient. The other swap remains live and may use a payment with an unused transaction ID and recipient/output pair before its deadline timestamp. A settlement whose ETH payout reverts consumes neither nullifier. Invalid proofs, late proofs, no-bid expiration, and default consume neither nullifier.

For multiple swaps intended to settle in the same deployment, a conforming solver MUST use one distinct Monero transaction ID and selected output key per swap and MUST NOT batch those swap payments into separate outputs of one Monero transaction. The first successful settlement would consume the shared `txid` and make every other settlement using it fail. Unrelated change or non-protocol outputs in a transaction remain permitted.

Hashing `txid` into a second nullifier adds no uniqueness and is omitted. Single use is deployment-local; global cross-contract or cross-chain uniqueness would require shared state and is not claimed.

### 7.2 Why the height and message remain

The replay controls solve different problems:

- `used_txid` prevents a transaction already consumed by this deployment from settling again.
- `used_output_key` prevents a selected output already consumed here for the same recipient from settling again under another txid.
- The swap-bound OutProof message prevents reuse of a harvested outgoing proof without the transaction key.
- When `min_payment_height` exceeds an old payment's inclusion height, the height comparison prevents that payment from using its original block and existing descendants at zero new target-search cost.

None proves canonical freshness. The original sender can generate a new message proof for an old transaction. It can also place that transaction in a fabricated later-height history, but then that altered history must obtain the protocol's chosen-key RandomX target hit. An attacker may precompute a fabricated high-height history for a known reused address. The height floor is therefore a cheap-replay barrier, not a trusted Monero clock or proof that work occurred after funding.

### 7.3 Shared block work

One qualifying `(randomx_key, hashing_blob(work_block))` pair may cover several distinct payment transactions committed by the same linked history. This is deliberate block-shared security. There is no `used_work` mapping.

Consequently, thresholds are not additive. If one result covers several swaps, the native search need only meet the largest `randomx_difficulty`, not the sum. The protocol imposes no aggregate escrow-value cap on work reuse. A successful settlement pays the bond with the escrow, and only the separate ZK cost remains per swap. Each swap still requires its own proof, unused `txid`, and unused recipient/output pair.

Making work single-use would add a public work identifier and permanent mapping, limit honest throughput to roughly one settlement per qualifying Monero block, and create races among already-paid solvers. That is incompatible with the minimal, smooth base protocol. A separate isolated-security deployment may add `used_work[hash(randomx_key, hashing_blob(work_block))]` if independent per-swap work is required.

## 8. Auction economics and liveness

### 8.1 Optionality

The user has no cancellation path after funding. If no solver bids, the escrow becomes refundable when the short auction ends. Otherwise, the auction's best quote and current bidder's fixed-percentage ETH bond become binding automatically.

Let `xmr_cost` be the ETH cost of acquiring and sending the XMR, and let `remaining_costs` include fees and proving:

```text
perform: eth_principal - xmr_cost - remaining_costs
default: -solver_bond
```

Performance is economically preferable while:

```text
solver_bond >=
    xmr_cost + remaining_costs - eth_principal
```

If the solver defaults, a successful expiration sends `eth_principal + solver_bond` directly to the user; the fixed percentage determines the compensation for delay and adverse price movement. No finite bond can force performance after an unbounded market move. The correct claim is elimination of cost-free optionality: default is a prepaid, user-compensating breach, not an impossibility. An incompatible user contract can make expiration revert, but the swap and its funds remain live for a later attempt rather than being deleted without payment.

The bond deters default only. Every successful settlement returns it with the principal, and a failed winner payout reverts the settlement. The bond adds no security against a fraudulent but valid chosen-key certificate.

A solver may wait to bid until a precomputed fraudulent certificate has already succeeded, then recover its bond on settlement. The bond neither prices failed pre-bid searches nor raises the cost of successful fraud.

An absurd winning quote can still cause a paid denial of service, but a defaulting attacker burns `solver_bond` and successful expiration sends the penalty to the user. A certificate produces a terminal settlement only when the winner accepts the principal and returned bond. A displaced quote is never revived. If one economic actor controls both the user and winning solver, default merely sends both deposits back toward that actor; no on-chain identity rule can prevent this Sybil case. The anti-optionality claim concerns economically independent counterparties.

### 8.2 One deadline

The sole `deadline_timestamp` covers EVM award finality, Monero inclusion, any wait for `work_block`, remote proving, and EVM proof inclusion. Separate broadcast, payment, proving, grace, and extension deadlines are either unenforceable or add optionality and are omitted.

The deadline timestamp is only a contract liveness boundary measured by the configured EVM chain's `block.timestamp`. It does not prove when the RandomX search occurred and does not limit adversarial precomputation. Its wall-clock interpretation relies on that chain's timestamp-validity and block-production rules.

For the honest strategy using public Monero blocks and the actual network key, a block qualifies approximately with probability:

```text
qualification_probability = min(
    1,
    network_difficulty / randomx_difficulty
)
```

An accepted public block whose network difficulty is at least `randomx_difficulty` qualifies deterministically. If the required difficulty is `difficulty_multiplier` times the network difficulty, the expected candidate count is approximately `difficulty_multiplier`. The solver may select `work_block` from at most `MAX_BLOCK_LINKS + 1` consecutive blocks beginning with `payment_block`; the guest evaluates only the selected block.

The UI chooses `randomx_difficulty` and `settlement_window_seconds` together as a risk preset and displays the exact duration in ordinary time units and seconds. After intent creation is included, it displays the actual `auction_end_timestamp` and `deadline_timestamp` recorded by the contract. Solvers price the resulting timing and proving risks into their bids.

## 9. Exact security claim

Subject to the assumptions below, an accepted proof establishes:

> There exists a canonically parsed version-2 pruned transaction representation with `unlock_time == 0`, containing one authenticated recipient output whose amount is at least `winning_xmr_amount`. Its transaction ID and the miner transaction ID are leaves of the same root in `payment_block`; the miner transaction gives `payment_block_height`; hashing-blob links commit that block into `work_block`; and complete `RandomX(randomx_key, hashing_blob(work_block))` meets `randomx_difficulty`.

For a uniform 256-bit RandomX result, one distinct pair is accepted with exact probability:

```text
hit_probability =
    (floor((2^256 - 1) / randomx_difficulty) + 1) / 2^256
```

After `attempts` distinct evaluations, success probability is:

```text
1 - (1 - hit_probability)^attempts
```

This relies on an adaptive chosen-key RandomX assumption: no feasible key class, preprocessing method, or cross-input correlation improves the hit rate. `randomx_difficulty` denotes nominal output rarity, not dollars, time, network hashrate, or ZK cycles.

The security and economic analysis additionally adopts these explicit scope rules:

- A RandomX result satisfying the user-selected difficulty is treated as sufficient work. The model assumes that such a result cannot feasibly be obtained for a `work_block` that was never included in the configured Monero blockchain.
- One block inclusion counts as the protocol's required one confirmation. Later orphaning does not retroactively invalidate a successful EVM settlement and losses caused by such a later reorganization are outside the protocol's security claim.
- A qualifying recipient payment is accounted to the swap without proving its economic purpose. The model assumes that a transaction-key holder does not use a payment made for an unrelated obligation as the swap payment.
- Transaction uniqueness is deployment-local. Reuse by a transaction-key holder across contracts or EVM chains is accepted and is not treated as a protocol violation.
- Solver preflight is part of the solver's trusted operation. A solver that bids on an invalid or infeasible intent accepts the resulting default risk, and a solver whose bidding address cannot accept the fixed-gas replacement refund accepts irreversible forfeiture of that refund.

The protocol also assumes:

- soundness of the fixed SP1 program and EVM verifier;
- collision and second-preimage resistance of the statement-domain, Monero transaction/tree, and `link_id` hashes;
- soundness of the outgoing-payment-proof elliptic-curve relation and RingCT output commitments;
- exact implementation of pinned serialization, arithmetic, and RandomX semantics;
- the pinned Solidity compiler output and supported EVM `CALL` gas schedule, including EIP-150 all-but-one-64th semantics, remaining within the bounds used to derive `MIN_GAS_BEFORE_REFUND`; and
- the configured EVM chain's `block.timestamp` monotonicity and permitted timestamp skew, plus EVM finality and block-production liveness, being adequate for the chosen deadline timestamp.

An accepted proof does not establish:

- that `payment_block`, an intermediate block, or `work_block` is public, canonical, or on a greatest-work chain;
- that any block except `work_block` has a proven RandomX result;
- that `randomx_key` is the actual Monero key or that `randomx_output` is an actual block's network PoW;
- that the payment transaction has valid inputs, signatures, range proofs, balance, fee, or unspent key images;
- that the recipient can spend the output on Monero's canonical chain;
- that `randomx_difficulty` equals current network difficulty;
- that a height or timestamp corresponds to EVM time;
- that work occurred after intent creation or before the deadline timestamp;
- independent work security for swaps sharing one final result; or
- immediate spendability before Monero's ordinary output-lock rules permit it.

## 10. User experience and administration

The intended honest user flow is:

1. Open a web application and enter any supported Monero address.
2. Enter the ETH amount and minimum acceptable XMR quote.
3. Accept a risk preset; the UI fills `min_payment_height`, `randomx_difficulty`, and `settlement_window_seconds`, and displays the exact duration, `BOND_BPS`, and the ETH bond.
4. Submit one EVM transaction to create and fund the intent; after inclusion, the UI displays the contract-recorded absolute auction-end and deadline timestamps.
5. Receive XMR in the ordinary Monero wallet.

The user installs no prover, RandomX implementation, cache generator, Monero node, bridge daemon, or protocol-specific desktop application. The user performs no successful-path acknowledgement and never generates a proof. After no bid or default, someone must call `expire`; a successful call sends the refund directly to the user, so there is no later withdrawal transaction. If the user is a contract that rejects ETH, `expire` reverts and remains retryable.

The solver uses an ordinary Monero transaction. No custom `tx_extra`, payment ID, swap tag, or special transaction builder is required. Its pruned transaction representation is witness data for the remote prover and is never a contract action.

Settlement makes `txid` and the selected output key public, directly linking the EVM swap to that Monero transaction and identifying its payment output. Reusing an address is allowed. A fresh subaddress remains an optional privacy recommendation only.

No administrator can alter a live recipient, quote, height, difficulty, auction-end timestamp, deadline timestamp, winner, verifier, RandomX key, cache, dataset, header, checkpoint, price, or payment attestation. Upgrades require a new immutable deployment; existing swaps remain governed by the deployment they funded.

## 11. Implementation requirements

The production Solidity build must use the pinned compiler's via-IR pipeline.
Stack-allocation limits are a compiler concern and must not be worked around by
adding source-level state, branches, or helper machinery to the protocol.

Before deployment, differential tests against the pinned Monero and official RandomX implementations must cover:

- canonical and rejected varints and transaction encodings;
- pruned version-2 transaction-ID calculation, raw-byte `txid` ordering, acceptance of canonical `unlock_time == 0`, and rejection of every nonzero height- or timestamp-form `unlock_time`;
- standard-address and subaddress outgoing proofs, primary/additional transaction public keys, and every supported payment-proof tuple equation;
- one in-range claimed recipient output, required tagged-output view tags, exact 16-member input rings, RingCT amount/mask decoding, and commitment reproduction;
- Monero tree hashes and independent single-leaf inclusion proofs at boundary tree sizes, including miner leaf zero, ordinary payment leaves, malformed or trailing paths, out-of-range indices, unequal computed roots, and root or transaction-count mismatches against `hashing_blob(payment_block)`;
- miner-transaction ID, `txin_gen` height extraction, and `min_payment_height` boundaries;
- version-16 hashing blobs, rejection of every other major version, the `link_id` string-length prefix, `payment_block = work_block`, and maximum link count;
- complete cache and dataset-item derivation;
- every RandomX instruction, address mode, branch, AES operation, and all four `CFROUND` modes;
- little-endian non-truncating difficulty multiplication;
- exact standard-ABI public values, including the dynamic 95-byte recipient field;
- mismatch rejection for every public field;
- same-`txid` settlement races;
- direct checked `BOND_BPS` floor arithmetic over representative and fuzzed principal/rate values, including a zero result, settlement-window-seconds minimum/maximum boundaries, `deadline_timestamp - auction_end_timestamp == settlement_window_seconds`, `uint256` timestamps above the `uint64` range, nonexistent/deleted swap rejection, exact bidder `msg.value`, and uniform self-raises;
- timestamp boundaries in which bids are accepted below and rejected at `auction_end_timestamp`; settlement is rejected below auction end, accepted exactly at auction end and immediately below the deadline, and rejected exactly at the deadline; no-bid expiration is accepted exactly at auction end; and winner-default expiration is rejected below and accepted exactly at the deadline;
- permitted repeated or jumping EVM timestamps, delayed block production, and proof that every auction, settlement, and expiration decision is independent of `block.number`;
- solver-client preflight rejection, before any bid, of malformed addresses, wrong-network prefixes or address types, noncanonical address points, points outside the prime-order subgroup, either identity address key, unsupported or infeasible amounts and heights, and difficulty/window-in-seconds combinations that do not admit the solver's settlement strategy; tests must also establish that Monero wallet RPC acceptance alone cannot bypass the guest-compatible address checks;
- one shared reentrancy guard across every mutating entry point, including callbacks that attempt each other entry point during bid refund, settlement, and expiration;
- `MIN_GAS_BEFORE_REFUND` boundaries and proof from the deployed bytecode that maximum supported `CALL` charges cannot invoke EIP-150 truncation or exhaust the required post-refund reserve;
- successful, reverting, and out-of-gas 10,000-gas replacement refunds; caller under-gassing; cold and maximum-cost supported recipient-account states; self-raises; adversarial return-data size; and rollback after a successful refund followed by a later failure;
- exact-or-revert settlement and expiration calls, including recipient failure, parent out-of-gas, guard-cleanup failure, retryability, and rollback of events, deletion, and `used_txid`; and
- collateral conservation and event correctness when bids are replaced, refunded, deliberately forfeited, settled, or expired.

The implementation must reject unsupported versions, trailing data, ambiguous encodings, an outer witness above 100,000,000 bytes, out-of-bounds framing lengths, excessive link counts, malformed inclusion paths, and any inclusion root or path shape inconsistent with the root and transaction count parsed from `hashing_blob(payment_block)`.

Independent review is not required before real-fund deployment. Independent audits are strongly recommended before large amounts of real funds are risked. Their scope should cover the guest, Solidity state accounting, SP1 verifier integration, cryptography, economics, and privacy disclosures.

The construction relies on these pinned Monero properties:

- [version-2 transaction-prefix and output serialization, including `unlock_time`](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/cryptonote_basic.h#L156-L201);
- [block-header serialization](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/cryptonote_basic.h#L483-L498) and [hashing-blob construction](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/cryptonote_format_utils.cpp#L1366-L1385);
- [transaction-tree leaf layout](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/cryptonote_format_utils.cpp#L1508-L1530) and the [`tree_hash` algorithm](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/crypto/tree-hash.c#L38-L106);
- [outgoing payment-proof generation and verification](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/wallet/wallet2.cpp#L11312-L11568);
- [miner-height extraction](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/cryptonote_format_utils.cpp#L781-L785);
- [little-endian difficulty checking](https://github.com/monero-project/monero/blob/25baaafad81a6e202a0cb5ee6df0b2c9b8a6ec64/src/cryptonote_basic/difficulty.cpp#L166-L187); and
- the [official RandomX implementation and specification](https://github.com/tevador/RandomX).

## 12. Deliberately absent machinery

Version 0.4 deliberately has none of the following:

- user cancellation;
- auction finalization or winner acceptance;
- fallback solvers or stored losing bids;
- separate payment, proving, grace, or extension deadlines;
- a terminal-state enum or permanent completed-swap record;
- a user-selected bond;
- stored `minimum_acceptable_xmr` after creation;
- `intent_hash`, `award_digest`, payment-context digest, or transaction nullifier;
- public block IDs, RandomX key/output, or cache/dataset fields;
- a RandomX seed calculation or administrator-supplied Monero data;
- intermediate-block PoW or transaction validation;
- a work-result nullifier;
- a withdrawal function or credit ledger; or
- user acknowledgement, receipt, or Monero-side protocol tag.

The remaining fields and branches each affect one of four irreducible properties: the awarded payment predicate, one target-hit certificate, transaction single use, or objective bonded payout.
