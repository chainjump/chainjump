// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { ISP1Verifier } from "./interfaces/ISP1Verifier.sol";

/// @title Bonded ETH-to-XMR intent swaps
/// @notice Escrows native ETH, awards the highest XMR quote, and settles only
///         against the immutable SP1 payment/RandomX predicate.
contract EthXmrIntentSwap {
    uint256 public constant BPS_DENOMINATOR = 10_000;
    uint256 public constant BID_REFUND_GAS = 10_000;
    /// @dev Calibrated for this repository's pinned Solidity 0.8.35 via-IR,
    ///      Prague bytecode. It covers the cold/value/new-account CALL envelope,
    ///      EIP-150, the full child allowance, both writes, event, and guard reset.
    uint256 public constant MIN_GAS_BEFORE_REFUND = 100_000;
    uint32 public constant MAX_BLOCK_LINKS = 64;
    uint8 public constant MONERO_MAINNET_STANDARD_PREFIX = 18;
    uint8 public constant MONERO_MAINNET_SUBADDRESS_PREFIX = 42;
    uint8 public constant MIN_RANDOMX_MAJOR_VERSION = 12;
    uint8 public constant MAX_RANDOMX_MAJOR_VERSION = 16;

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
    error BondOverflow();
    error PrincipalAndBondOverflow();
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

        uint256 bond = solverBond(msg.value);
        if (bond == 0) revert ZeroIntentField();
        if (msg.value > type(uint256).max - bond) revert PrincipalAndBondOverflow();

        // Timestamp arithmetic and its narrowing are explicit protocol checks.
        // forge-lint: disable-next-line(block-timestamp)
        if (block.timestamp > type(uint256).max - AUCTION_SECONDS) revert TimestampOverflow();
        uint256 auctionEnd = block.timestamp + AUCTION_SECONDS;
        if (auctionEnd > type(uint64).max) revert TimestampOverflow();
        if (auctionEnd > type(uint256).max - settlementWindowSeconds) {
            revert TimestampOverflow();
        }
        uint256 deadline = auctionEnd + settlementWindowSeconds;
        if (deadline > type(uint64).max) revert TimestampOverflow();

        uint256 counter = intentCounter + 1;
        intentCounter = counter;
        swapId = keccak256(abi.encode(block.chainid, address(this), counter));

        LiveSwap storage swap = _liveSwaps[swapId];
        swap.user = msg.sender;
        swap.recipientAddress = recipientAddress;
        swap.ethPrincipal = msg.value;
        swap.bestXmrAmount = minXmrAmount - 1;
        swap.minPaymentHeight = minPaymentHeight;
        swap.randomxDifficulty = randomxDifficulty;
        // Both values were bounded by uint64.max immediately above.
        // forge-lint: disable-next-line(unsafe-typecast)
        swap.auctionEndTimestamp = uint64(auctionEnd);
        // forge-lint: disable-next-line(unsafe-typecast)
        swap.deadlineTimestamp = uint64(deadline);

        emit IntentCreated(
            swapId,
            msg.sender,
            recipientAddress,
            msg.value,
            minXmrAmount,
            minPaymentHeight,
            randomxDifficulty,
            swap.auctionEndTimestamp,
            swap.deadlineTimestamp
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
        address winner = swap.bestSolver;
        uint256 principal = swap.ethPrincipal;
        uint256 payout;

        if (winner == address(0)) {
            // forge-lint: disable-next-line(block-timestamp)
            if (block.timestamp < swap.auctionEndTimestamp) revert AuctionNotEnded();
            payout = principal;
        } else {
            // forge-lint: disable-next-line(block-timestamp)
            if (block.timestamp < swap.deadlineTimestamp) revert SettlementDeadlineNotReached();
            payout = principal + solverBond(principal);
        }

        delete _liveSwaps[swapId];
        emit SwapExpired(swapId);
        _sendEthExact(user, payout);
    }

    /// @notice Derive the exact ceil-rounded leader bond for a principal.
    function solverBond(uint256 ethPrincipal) public view returns (uint256 bond) {
        uint256 whole = ethPrincipal / BPS_DENOMINATOR;
        uint256 remainder = ethPrincipal % BPS_DENOMINATOR;
        uint256 bps = BOND_BPS;
        if (whole != 0 && bps > type(uint256).max / whole) revert BondOverflow();
        uint256 wholeProduct = whole * bps;
        // `remainder < 10_000` and `bps <= uint32.max`, so this product
        // and its rounding addition cannot overflow.
        uint256 roundedRemainder = (remainder * bps + BPS_DENOMINATOR - 1) / BPS_DENOMINATOR;
        if (wholeProduct > type(uint256).max - roundedRemainder) revert BondOverflow();
        bond = wholeProduct + roundedRemainder;
    }

    /// @notice Read one live record; missing and terminal identifiers are identical.
    function getSwap(bytes32 swapId) external view returns (LiveSwap memory) {
        LiveSwap storage swap = _getLiveSwap(swapId);
        return swap;
    }

    function _getLiveSwap(bytes32 swapId) internal view returns (LiveSwap storage swap) {
        swap = _liveSwaps[swapId];
        if (swap.user == address(0)) revert SwapNotFound();
    }

    function _verifyProof(bytes memory publicValues, bytes calldata proof) internal view {
        bytes memory callData = abi.encodeWithSelector(
            ISP1Verifier.verifyProof.selector, PROGRAM_VKEY, publicValues, proof
        );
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
