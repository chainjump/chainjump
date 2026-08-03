// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { ISP1Verifier } from "./interfaces/ISP1Verifier.sol";

/// @title Bonded ETH-to-XMR intent swaps
/// @notice Escrows native ETH, awards the highest XMR quote, and settles only
///         against the immutable SP1 payment/RandomX predicate.
contract EthXmrIntentSwap {
    uint256 private constant _BPS_DENOMINATOR = 10_000;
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
        uint64 auctionEndTimestamp;
        uint64 deadlineTimestamp;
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
    uint256 private _reentrancyStatus;

    event IntentCreated(
        bytes32 indexed swapId,
        address indexed user,
        bytes recipientAddress,
        uint256 ethPrincipal,
        uint64 minXmrAmount,
        uint64 minPaymentHeight,
        uint128 randomxDifficulty,
        uint64 auctionEndTimestamp,
        uint64 deadlineTimestamp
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
    error TimestampOverflow();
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

        // The deadline is later than the auction end, so bounding it also
        // proves that both timestamps can be narrowed to uint64.
        uint256 auctionEnd = block.timestamp + AUCTION_SECONDS;
        uint256 deadline = auctionEnd + settlementWindowSeconds;
        if (deadline > type(uint64).max) revert TimestampOverflow();
        // forge-lint: disable-next-line(unsafe-typecast)
        uint64 auctionEndTimestamp = uint64(auctionEnd);
        // forge-lint: disable-next-line(unsafe-typecast)
        uint64 deadlineTimestamp = uint64(deadline);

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
        // forge-lint: disable-next-line(block-timestamp)
        if (block.timestamp >= swap.auctionEndTimestamp) revert AuctionClosed();
        if (bidXmrAmount <= swap.bestXmrAmount) revert BidTooLow();

        uint256 bond = solverBond(swap.ethPrincipal);
        if (msg.value != bond) revert IncorrectBond(bond, msg.value);

        address oldSolver = swap.bestSolver;
        if (oldSolver != address(0)) {
            uint256 available = gasleft();
            if (available < MIN_GAS_BEFORE_REFUND) {
                revert InsufficientGasForRefund(available, MIN_GAS_BEFORE_REFUND);
            }
            // Deliberately ignore failure and use zero output/return-data size so
            // an adversarial callback cannot make the parent copy return data.
            assembly ("memory-safe") {
                pop(call(BID_REFUND_GAS, oldSolver, bond, 0, 0, 0, 0))
            }
        }

        swap.bestSolver = msg.sender;
        swap.bestXmrAmount = bidXmrAmount;
        emit BestBidChanged(swapId, msg.sender, bidXmrAmount);
    }

    /// @notice Settle during the awarded interval using the fixed combined proof.
    function settle(bytes32 swapId, bytes32 txid, bytes calldata proof) external nonReentrant {
        LiveSwap storage swap = _getLiveSwap(swapId);
        address winner = swap.bestSolver;
        if (winner == address(0)) revert NoWinningSolver();
        // EVM timestamps are the protocol's explicit settlement clock.
        // forge-lint: disable-next-line(block-timestamp)
        if (block.timestamp < swap.auctionEndTimestamp) revert AuctionNotEnded();
        // forge-lint: disable-next-line(block-timestamp)
        if (block.timestamp >= swap.deadlineTimestamp) revert SettlementDeadlineReached();
        if (usedTxid[txid]) revert TransactionAlreadyUsed();

        bytes memory publicValues = abi.encode(
            swapId,
            swap.recipientAddress,
            swap.bestXmrAmount,
            swap.minPaymentHeight,
            swap.randomxDifficulty,
            txid
        );
        _verifyProof(publicValues, proof);

        uint256 principal = swap.ethPrincipal;
        uint256 payout = principal + solverBond(principal);
        usedTxid[txid] = true;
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
            // forge-lint: disable-next-line(block-timestamp)
            if (block.timestamp < swap.auctionEndTimestamp) revert AuctionNotEnded();
        } else {
            // forge-lint: disable-next-line(block-timestamp)
            if (block.timestamp < swap.deadlineTimestamp) revert SettlementDeadlineNotReached();
            principal += solverBond(principal);
        }

        delete _liveSwaps[swapId];
        emit SwapExpired(swapId);
        _sendEthExact(user, principal);
    }

    /// @notice Derive the exact ceil-rounded leader bond for a principal.
    function solverBond(uint256 ethPrincipal) public view returns (uint256) {
        return (ethPrincipal * BOND_BPS + _BPS_DENOMINATOR - 1) / _BPS_DENOMINATOR;
    }

    /// @notice Read one live record; missing and terminal identifiers are identical.
    function getSwap(bytes32 swapId) external view returns (LiveSwap memory) {
        return _getLiveSwap(swapId);
    }

    function _getLiveSwap(bytes32 swapId) internal view returns (LiveSwap storage swap) {
        swap = _liveSwaps[swapId];
        if (swap.user == address(0)) revert SwapNotFound();
    }

    function _verifyProof(bytes memory publicValues, bytes calldata proof) internal view {
        if (proof.length < 4 || bytes4(proof[:4]) != SP1_VERIFIER_SELECTOR) {
            revert ProofVerificationFailed();
        }
        bytes memory callData =
            abi.encodeCall(ISP1Verifier.verifyProof, (PROGRAM_VKEY, publicValues, proof));
        address verifier = SP1_VERIFIER;
        bool success;
        assembly ("memory-safe") {
            success := staticcall(gas(), verifier, add(callData, 32), mload(callData), 0, 0)
        }
        if (!success) revert ProofVerificationFailed();
    }

    function _sendEthExact(address recipient, uint256 amount) internal {
        bool success;
        assembly ("memory-safe") {
            success := call(gas(), recipient, amount, 0, 0, 0, 0)
        }
        if (!success) revert EthTransferFailed(recipient, amount);
    }
}
