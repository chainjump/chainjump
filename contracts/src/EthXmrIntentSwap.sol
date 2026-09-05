// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

/// @notice Minimal interface implemented by the immutable SP1 verifier gateway.
interface ISP1Verifier {
    function verifyProof(bytes32 programVKey, bytes calldata publicValues, bytes calldata proof)
        external
        view;
}

/// @title Bonded ETH-to-XMR intent swaps
/// @notice Escrows native ETH, awards the highest XMR quote, and settles only
///         against the immutable SP1 payment/RandomX predicate.
contract EthXmrIntentSwap {
    /// @notice Route selector for the SP1 v6.1.0 Groth16 verifier.
    /// @dev This is the first four bytes of SHA-256(groth16_vk.bin). A different
    ///      proof system or circuit version requires a new contract deployment.
    bytes4 public constant SP1_VERIFIER_SELECTOR = 0x4388a21c;
    uint256 public constant BID_REFUND_GAS = 10_000;
    /// @dev Calibrated for this repository's pinned Solidity 0.8.35 via-IR,
    ///      Prague bytecode. It covers the cold/value/new-account CALL envelope,
    ///      EIP-150, the full child allowance, both writes, event, and guard reset.
    uint256 public constant MIN_GAS_BEFORE_REFUND = 100_000;
    uint256 private constant _NOT_ENTERED = 1;
    uint256 private constant _ENTERED = 2;

    struct LiveSwap {
        address user;
        bytes recipientAddress;
        uint256 ethPrincipal;
        address bestSolver;
        uint64 bestXmrAmount;
        uint64 minPaymentHeight;
        uint128 randomxDifficulty;
        uint256 auctionEndTimestamp;
        uint256 deadlineTimestamp;
    }

    address public immutable SP1_VERIFIER;
    bytes32 public immutable PROGRAM_VKEY;
    uint32 public immutable BOND_BPS;
    uint32 public immutable AUCTION_SECONDS;
    uint32 public immutable MIN_SETTLEMENT_WINDOW_SECONDS;
    uint32 public immutable MAX_SETTLEMENT_WINDOW_SECONDS;

    uint256 public intentCounter;
    mapping(bytes32 swapId => LiveSwap swap) private _liveSwaps;
    mapping(bytes32 txid => bool consumed) public usedTxid;
    /// @notice Consumed keccak256(abi.encode(recipientAddress, outputKey)) values.
    /// @dev Reject repeated keys for one recipient without letting another recipient
    ///      consume that recipient's output through a different swap.
    mapping(bytes32 nullifier => bool consumed) public usedOutputKey;
    uint256 private _reentrancyStatus;

    event IntentCreated(
        bytes32 indexed swapId,
        address indexed user,
        bytes recipientAddress,
        uint256 ethPrincipal,
        uint64 minXmrAmount,
        uint64 minPaymentHeight,
        uint128 randomxDifficulty,
        uint256 auctionEndTimestamp,
        uint256 deadlineTimestamp
    );
    event BestBidChanged(bytes32 indexed swapId, address indexed bestSolver, uint64 bidXmrAmount);
    event SwapSettled(bytes32 indexed swapId, bytes32 indexed txid);
    event SwapExpired(bytes32 indexed swapId);

    error Reentrancy();
    error InvalidVerifier();
    error InvalidProgramVKey();
    error InvalidDeploymentParameters();
    error InvalidRecipientLength();
    error ZeroPrincipal();
    error ZeroIntentField();
    error InvalidSettlementWindow();
    error SwapNotFound();
    error AuctionClosed();
    error AuctionNotEnded();
    error BidTooLow();
    error IncorrectBond(uint256 expected, uint256 actual);
    error InsufficientGasForRefund(uint256 available, uint256 required);
    error NoWinningSolver();
    error SettlementDeadlineReached();
    error SettlementDeadlineNotReached();
    error TransactionAlreadyUsed();
    error OutputAlreadyUsed();
    error ProofVerificationFailed();
    error EthTransferFailed(address recipient, uint256 amount);

    constructor(
        address sp1Verifier,
        bytes32 programVKey,
        uint32 bondBps,
        uint32 auctionSeconds,
        uint32 minSettlementWindowSeconds,
        uint32 maxSettlementWindowSeconds
    ) {
        if (sp1Verifier.code.length == 0) {
            revert InvalidVerifier();
        }
        if (programVKey == bytes32(0)) revert InvalidProgramVKey();
        if (
            bondBps == 0 || auctionSeconds == 0 || minSettlementWindowSeconds == 0
                || minSettlementWindowSeconds > maxSettlementWindowSeconds
        ) revert InvalidDeploymentParameters();

        SP1_VERIFIER = sp1Verifier;
        PROGRAM_VKEY = programVKey;
        BOND_BPS = bondBps;
        AUCTION_SECONDS = auctionSeconds;
        MIN_SETTLEMENT_WINDOW_SECONDS = minSettlementWindowSeconds;
        MAX_SETTLEMENT_WINDOW_SECONDS = maxSettlementWindowSeconds;
        _reentrancyStatus = _NOT_ENTERED;
    }

    modifier nonReentrant() {
        if (_reentrancyStatus != _NOT_ENTERED) revert Reentrancy();
        _reentrancyStatus = _ENTERED;
        _;
        _reentrancyStatus = _NOT_ENTERED;
    }

    /// @notice Irrevocably fund a new intent and open its auction.
    function createIntent(
        bytes calldata recipientAddress,
        uint64 minXmrAmount,
        uint64 minPaymentHeight,
        uint128 randomxDifficulty,
        uint32 settlementWindowSeconds
    ) external payable nonReentrant returns (bytes32 swapId) {
        if (recipientAddress.length != 95) {
            revert InvalidRecipientLength();
        }
        if (msg.value == 0) revert ZeroPrincipal();
        if (minXmrAmount == 0 || minPaymentHeight == 0 || randomxDifficulty == 0) {
            revert ZeroIntentField();
        }
        if (
            settlementWindowSeconds < MIN_SETTLEMENT_WINDOW_SECONDS
                || settlementWindowSeconds > MAX_SETTLEMENT_WINDOW_SECONDS
        ) revert InvalidSettlementWindow();

        uint256 auctionEndTimestamp = block.timestamp + AUCTION_SECONDS;
        uint256 deadlineTimestamp = auctionEndTimestamp + settlementWindowSeconds;

        uint256 counter = ++intentCounter;
        swapId = keccak256(abi.encode(block.chainid, address(this), counter));

        _liveSwaps[swapId] = LiveSwap({
            user: msg.sender,
            recipientAddress: recipientAddress,
            ethPrincipal: msg.value,
            bestSolver: address(0),
            bestXmrAmount: minXmrAmount - 1,
            minPaymentHeight: minPaymentHeight,
            randomxDifficulty: randomxDifficulty,
            auctionEndTimestamp: auctionEndTimestamp,
            deadlineTimestamp: deadlineTimestamp
        });

        emit IntentCreated(
            swapId,
            msg.sender,
            recipientAddress,
            msg.value,
            minXmrAmount,
            minPaymentHeight,
            randomxDifficulty,
            auctionEndTimestamp,
            deadlineTimestamp
        );
    }

    /// @notice Replace the current leader with a strictly larger XMR quote.
    function placeBid(bytes32 swapId, uint64 bidXmrAmount) external payable nonReentrant {
        LiveSwap storage swap = _getLiveSwap(swapId);
        // EVM timestamps are the protocol's explicit auction clock.
        if (block.timestamp >= swap.auctionEndTimestamp) revert AuctionClosed();
        if (bidXmrAmount <= swap.bestXmrAmount) revert BidTooLow();

        uint256 bond = (swap.ethPrincipal * BOND_BPS) / 10_000;
        if (msg.value != bond) revert IncorrectBond(bond, msg.value);

        address oldSolver = swap.bestSolver;
        if (oldSolver != address(0)) {
            uint256 available = gasleft();
            if (available < MIN_GAS_BEFORE_REFUND) {
                revert InsufficientGasForRefund(available, MIN_GAS_BEFORE_REFUND);
            }
            // Refund failure is intentionally ignored so it cannot veto a replacement bid.
            // forge-lint: disable-next-line(unchecked-call)
            payable(oldSolver).call{ value: bond, gas: BID_REFUND_GAS }("");
        }

        swap.bestSolver = msg.sender;
        swap.bestXmrAmount = bidXmrAmount;
        emit BestBidChanged(swapId, msg.sender, bidXmrAmount);
    }

    /// @notice Settle during the awarded interval using the fixed combined proof.
    function settle(bytes32 swapId, bytes32 txid, bytes32 outputKey, bytes calldata proof)
        external
        nonReentrant
    {
        LiveSwap storage swap = _getLiveSwap(swapId);
        address winner = swap.bestSolver;
        if (winner == address(0)) revert NoWinningSolver();
        // EVM timestamps are the protocol's explicit settlement clock.
        if (block.timestamp < swap.auctionEndTimestamp) revert AuctionNotEnded();
        if (block.timestamp >= swap.deadlineTimestamp) revert SettlementDeadlineReached();
        if (usedTxid[txid]) revert TransactionAlreadyUsed();
        bytes32 nullifier = keccak256(abi.encode(swap.recipientAddress, outputKey));
        if (usedOutputKey[nullifier]) revert OutputAlreadyUsed();

        bytes memory publicValues = abi.encode(
            swapId,
            swap.recipientAddress,
            swap.bestXmrAmount,
            swap.minPaymentHeight,
            swap.randomxDifficulty,
            txid,
            outputKey
        );
        if (proof.length < 4 || bytes4(proof[:4]) != SP1_VERIFIER_SELECTOR) {
            revert ProofVerificationFailed();
        }
        try ISP1Verifier(SP1_VERIFIER).verifyProof(PROGRAM_VKEY, publicValues, proof) { }
        catch {
            revert ProofVerificationFailed();
        }

        uint256 principal = swap.ethPrincipal;
        uint256 payout = principal + (principal * BOND_BPS) / 10_000;
        usedTxid[txid] = true;
        usedOutputKey[nullifier] = true;
        delete _liveSwaps[swapId];
        emit SwapSettled(swapId, txid);
        _sendEthExact(winner, payout);
    }

    /// @notice Expire a no-bid intent at auction end or a winning intent at its deadline.
    function expire(bytes32 swapId) external nonReentrant {
        LiveSwap storage swap = _getLiveSwap(swapId);
        address user = swap.user;
        uint256 principal = swap.ethPrincipal;

        if (swap.bestSolver == address(0)) {
            if (block.timestamp < swap.auctionEndTimestamp) revert AuctionNotEnded();
        } else {
            if (block.timestamp < swap.deadlineTimestamp) revert SettlementDeadlineNotReached();
            principal += (principal * BOND_BPS) / 10_000;
        }

        delete _liveSwaps[swapId];
        emit SwapExpired(swapId);
        _sendEthExact(user, principal);
    }

    /// @notice Read one live record; missing and terminal identifiers are identical.
    function getSwap(bytes32 swapId) external view returns (LiveSwap memory) {
        return _getLiveSwap(swapId);
    }

    function _getLiveSwap(bytes32 swapId) internal view returns (LiveSwap storage swap) {
        swap = _liveSwaps[swapId];
        if (swap.user == address(0)) revert SwapNotFound();
    }

    function _sendEthExact(address recipient, uint256 amount) internal {
        (bool success,) = payable(recipient).call{ value: amount }("");
        if (!success) revert EthTransferFailed(recipient, amount);
    }
}
