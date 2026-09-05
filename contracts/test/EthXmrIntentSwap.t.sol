// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Test } from "forge-std/Test.sol";
import { Vm } from "forge-std/Vm.sol";
import { EthXmrIntentSwap } from "../src/EthXmrIntentSwap.sol";
import {
    CleanupStarvingReceiver,
    GasBurningReceiver,
    LargeReturnVerifier,
    LargeReturnReceiver,
    LargeRevertVerifier,
    MockSP1Verifier,
    MutatingVerifier,
    ReenteringReceiver,
    RefundGasRecorder,
    RejectEther,
    ToggleEtherReceiver
} from "./mocks/SwapMocks.sol";

contract EthXmrIntentSwapTest is Test {
    uint32 internal constant BOND_BPS = 1_500;
    uint32 internal constant AUCTION_SECONDS = 60;
    uint32 internal constant MIN_WINDOW = 120;
    uint32 internal constant MAX_WINDOW = 7 days;
    uint32 internal constant WINDOW = 1 hours;
    bytes32 internal constant VKEY = bytes32(uint256(0x1234));
    bytes32 internal constant TXID = bytes32(uint256(0x9876));
    bytes internal constant PROOF = hex"4388a21cdeadbeef";

    MockSP1Verifier internal verifier;
    EthXmrIntentSwap internal swapContract;
    address internal user = makeAddr("user");
    address internal solver = makeAddr("solver");
    address internal secondSolver = makeAddr("second-solver");
    address internal relayer = makeAddr("relayer");
    bytes internal recipient;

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

    function setUp() public {
        verifier = new MockSP1Verifier();
        swapContract = new EthXmrIntentSwap(
            address(verifier), VKEY, BOND_BPS, AUCTION_SECONDS, MIN_WINDOW, MAX_WINDOW
        );
        recipient = bytes(
            "4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra"
        );
        vm.deal(user, 1_000_000 ether);
        vm.deal(solver, 1_000_000 ether);
        vm.deal(secondSolver, 1_000_000 ether);
        vm.deal(relayer, 1_000_000 ether);
    }

    function testDeploymentConstantsAndValidation() public {
        assertEq(swapContract.SP1_VERIFIER(), address(verifier));
        assertEq(swapContract.SP1_VERIFIER_SELECTOR(), bytes4(0x4388a21c));
        assertEq(swapContract.PROGRAM_VKEY(), VKEY);
        assertEq(swapContract.BOND_BPS(), BOND_BPS);
        assertEq(swapContract.AUCTION_SECONDS(), AUCTION_SECONDS);
        assertEq(swapContract.MIN_SETTLEMENT_WINDOW_SECONDS(), MIN_WINDOW);
        assertEq(swapContract.MAX_SETTLEMENT_WINDOW_SECONDS(), MAX_WINDOW);
        assertEq(swapContract.BID_REFUND_GAS(), 10_000);

        vm.expectRevert(EthXmrIntentSwap.InvalidVerifier.selector);
        new EthXmrIntentSwap(address(0x1234), VKEY, 1, 1, 1, 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidProgramVKey.selector);
        new EthXmrIntentSwap(address(verifier), bytes32(0), 1, 1, 1, 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidDeploymentParameters.selector);
        new EthXmrIntentSwap(address(verifier), VKEY, 0, 1, 1, 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidDeploymentParameters.selector);
        new EthXmrIntentSwap(address(verifier), VKEY, 1, 0, 1, 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidDeploymentParameters.selector);
        new EthXmrIntentSwap(address(verifier), VKEY, 1, 1, 0, 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidDeploymentParameters.selector);
        new EthXmrIntentSwap(address(verifier), VKEY, 1, 1, 2, 1);
    }

    function testRustGuestJournalFixtureMatchesSolidityAbiExactly() public pure {
        bytes memory rustRecipient = bytes(
            "4AdjxfpurQh3jkGXBaUCK19GEkqd6h4AfeYK9bfu4JT9eRNGSunPdhd43yGQYLWKxshBnnq8nRkFfPcUwfqpihwJM2iZnGr"
        );
        bytes memory encoded = abi.encode(
            bytes32(uint256(0x1111111111111111111111111111111111111111111111111111111111111111)),
            rustRecipient,
            uint64(4_200_000_000),
            uint64(3_123_456),
            uint128(1),
            bytes32(0xc7b13e0d631aff8703800499402ac2b8920c8e9e9653054a6630ba788a5143e6),
            bytes32(0x9dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256)
        );
        bytes memory rustFixture =
            hex"111111111111111111111111111111111111111111111111111111111111111100000000000000000000000000000000000000000000000000000000000000e000000000000000000000000000000000000000000000000000000000fa56ea0000000000000000000000000000000000000000000000000000000000002fa9000000000000000000000000000000000000000000000000000000000000000001c7b13e0d631aff8703800499402ac2b8920c8e9e9653054a6630ba788a5143e69dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256000000000000000000000000000000000000000000000000000000000000005f3441646a78667075725168336a6b4758426155434b313947456b7164366834416665594b39626675344a543965524e4753756e506468643433794751594c574b787368426e6e71386e526b4666506355776671706968774a4d32695a6e477200";
        assertEq(encoded.length, 352);
        assertEq(encoded, rustFixture);
    }

    function testRecipientOutputNullifierMatchesRustFixture() public pure {
        bytes memory rustRecipient = bytes(
            "4AdjxfpurQh3jkGXBaUCK19GEkqd6h4AfeYK9bfu4JT9eRNGSunPdhd43yGQYLWKxshBnnq8nRkFfPcUwfqpihwJM2iZnGr"
        );
        bytes32 outputKey = 0x9dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256;
        assertEq(
            keccak256(abi.encode(rustRecipient, outputKey)),
            0xd2fb92cffa0569989d39c8b55d8b20178b36ce24900b5d0e7741b11ca194299b
        );
    }

    function testCreateStoresExactTermsEmitsAndDerivesDomainId() public {
        uint256 principal = 7 ether + 3;
        uint64 minimum = 12_345;
        uint64 height = 4_000_000;
        uint128 difficulty = 987_654_321;
        uint256 auctionEnd = block.timestamp + AUCTION_SECONDS;
        uint256 deadline = auctionEnd + WINDOW;
        bytes32 expectedId = keccak256(abi.encode(block.chainid, address(swapContract), 1));

        vm.expectEmit(true, true, false, true, address(swapContract));
        emit IntentCreated(
            expectedId,
            user,
            recipient,
            principal,
            minimum,
            height,
            difficulty,
            auctionEnd,
            deadline
        );
        vm.prank(user);
        bytes32 swapId = swapContract.createIntent{ value: principal }(
            recipient, minimum, height, difficulty, WINDOW
        );

        assertEq(swapId, expectedId);
        assertEq(swapContract.intentCounter(), 1);
        EthXmrIntentSwap.LiveSwap memory live = swapContract.getSwap(swapId);
        assertEq(live.user, user);
        assertEq(live.recipientAddress, recipient);
        assertEq(live.ethPrincipal, principal);
        assertEq(live.bestSolver, address(0));
        assertEq(live.bestXmrAmount, minimum - 1);
        assertEq(live.minPaymentHeight, height);
        assertEq(live.randomxDifficulty, difficulty);
        assertEq(live.auctionEndTimestamp, auctionEnd);
        assertEq(live.deadlineTimestamp, deadline);
        assertEq(live.deadlineTimestamp - live.auctionEndTimestamp, WINDOW);
        assertEq(address(swapContract).balance, principal);
    }

    function testCreateRejectsEveryInvalidTermWithoutIncrementingCounter() public {
        vm.startPrank(user);
        vm.expectRevert(EthXmrIntentSwap.InvalidRecipientLength.selector);
        swapContract.createIntent{ value: 1 }(new bytes(94), 1, 1, 1, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.InvalidRecipientLength.selector);
        swapContract.createIntent{ value: 1 }(new bytes(96), 1, 1, 1, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.ZeroPrincipal.selector);
        swapContract.createIntent(recipient, 1, 1, 1, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.ZeroIntentField.selector);
        swapContract.createIntent{ value: 1 }(recipient, 0, 1, 1, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.ZeroIntentField.selector);
        swapContract.createIntent{ value: 1 }(recipient, 1, 0, 1, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.ZeroIntentField.selector);
        swapContract.createIntent{ value: 1 }(recipient, 1, 1, 0, WINDOW);
        vm.expectRevert(EthXmrIntentSwap.InvalidSettlementWindow.selector);
        swapContract.createIntent{ value: 1 }(recipient, 1, 1, 1, MIN_WINDOW - 1);
        vm.expectRevert(EthXmrIntentSwap.InvalidSettlementWindow.selector);
        swapContract.createIntent{ value: 1 }(recipient, 1, 1, 1, MAX_WINDOW + 1);
        vm.stopPrank();
        assertEq(swapContract.intentCounter(), 0);
        assertEq(address(swapContract).balance, 0);
    }

    function testCreateAcceptsWindowEndpoints() public {
        vm.startPrank(user);
        swapContract.createIntent{ value: 1 }(recipient, 1, 1, 1, MIN_WINDOW);
        swapContract.createIntent{ value: 1 }(recipient, 1, 1, 1, MAX_WINDOW);
        vm.stopPrank();
        assertEq(swapContract.intentCounter(), 2);
    }

    function testCreateUsesUint256TimestampsWithoutNarrowing() public {
        uint256 timestamp = uint256(type(uint64).max) + 1;
        vm.warp(timestamp);
        vm.prank(user);
        bytes32 swapId = swapContract.createIntent{ value: 1 }(recipient, 1, 1, 1, MIN_WINDOW);

        EthXmrIntentSwap.LiveSwap memory live = swapContract.getSwap(swapId);
        assertEq(live.auctionEndTimestamp, timestamp + AUCTION_SECONDS);
        assertEq(live.deadlineTimestamp, timestamp + AUCTION_SECONDS + MIN_WINDOW);
    }

    function testBondUsesFloorDivisionAndCanBeZero() public {
        (bytes32 zeroBondSwap,) = _create(1);
        vm.prank(solver);
        swapContract.placeBid(zeroBondSwap, 1_000);
        assertEq(swapContract.getSwap(zeroBondSwap).bestSolver, solver);

        (bytes32 roundedDownSwap,) = _create(10_001);
        vm.prank(solver);
        vm.expectRevert(
            abi.encodeWithSelector(EthXmrIntentSwap.IncorrectBond.selector, 1_500, 1_501)
        );
        swapContract.placeBid{ value: 1_501 }(roundedDownSwap, 1_000);
        vm.prank(solver);
        swapContract.placeBid{ value: 1_500 }(roundedDownSwap, 1_000);
    }

    function testFirstBidAndReplacementRefundAtAuctionBoundary() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(10 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        uint256 solverBefore = solver.balance;

        vm.expectEmit(true, true, false, true, address(swapContract));
        emit BestBidChanged(swapId, solver, 1_000);
        vm.prank(solver);
        swapContract.placeBid{ value: bond }(swapId, 1_000);
        assertEq(solver.balance, solverBefore - bond);

        uint256 secondBefore = secondSolver.balance;
        vm.prank(secondSolver);
        swapContract.placeBid{ value: bond }(swapId, 1_001);
        assertEq(solver.balance, solverBefore);
        assertEq(secondSolver.balance, secondBefore - bond);
        assertEq(address(swapContract).balance, live.ethPrincipal + bond);
        EthXmrIntentSwap.LiveSwap memory awarded = swapContract.getSwap(swapId);
        assertEq(awarded.bestSolver, secondSolver);
        assertEq(awarded.bestXmrAmount, 1_001);

        vm.warp(live.auctionEndTimestamp);
        vm.prank(solver);
        vm.expectRevert(EthXmrIntentSwap.AuctionClosed.selector);
        swapContract.placeBid{ value: bond }(swapId, 2_000);
    }

    function testBidChecksAllTermsBeforeAttemptingRefundAndSupportsSelfRaise() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(3 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.prank(solver);
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        vm.prank(secondSolver);
        vm.expectRevert(
            abi.encodeWithSelector(EthXmrIntentSwap.IncorrectBond.selector, bond, bond - 1)
        );
        swapContract.placeBid{ value: bond - 1 }(swapId, 1_001);
        vm.prank(secondSolver);
        vm.expectRevert(
            abi.encodeWithSelector(EthXmrIntentSwap.IncorrectBond.selector, bond, bond + 1)
        );
        swapContract.placeBid{ value: bond + 1 }(swapId, 1_001);
        vm.prank(secondSolver);
        vm.expectRevert(EthXmrIntentSwap.BidTooLow.selector);
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        uint256 before = solver.balance;
        vm.prank(solver);
        swapContract.placeBid{ value: bond }(swapId, 1_500);
        assertEq(solver.balance, before);
        EthXmrIntentSwap.LiveSwap memory raised = swapContract.getSwap(swapId);
        assertEq(raised.bestSolver, solver);
        assertEq(raised.bestXmrAmount, 1_500);
        assertEq(address(swapContract).balance, live.ethPrincipal + bond);
    }

    function testReplacementRefundFailureIsForfeitedAndNeverCredited() public {
        RejectEther rejecting = new RejectEther();
        vm.deal(address(rejecting), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(10 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.prank(address(rejecting));
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        vm.prank(secondSolver);
        swapContract.placeBid{ value: bond }(swapId, 1_001);
        assertEq(address(rejecting).balance, 100 ether - bond);
        assertEq(address(swapContract).balance, live.ethPrincipal + 2 * bond);

        vm.warp(live.deadlineTimestamp);
        uint256 userBefore = user.balance;
        swapContract.expire(swapId);
        assertEq(user.balance, userBefore + live.ethPrincipal + bond);
        assertEq(address(swapContract).balance, bond);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.getSwap(swapId);
    }

    function testLargeReturnDataCannotVetoReplacement() public {
        LargeReturnReceiver incumbent = new LargeReturnReceiver();
        vm.deal(address(incumbent), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(2 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.prank(address(incumbent));
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        vm.prank(secondSolver);
        swapContract.placeBid{ value: bond }(swapId, 1_001);
        assertEq(swapContract.getSwap(swapId).bestSolver, secondSolver);
    }

    function testSettlementReconstructsExactJournalAndPaysRecordedWinnerPermissionlessly() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _createAndBid(8 ether, solver);
        bytes memory publicValues = abi.encode(
            swapId,
            recipient,
            live.bestXmrAmount,
            live.minPaymentHeight,
            live.randomxDifficulty,
            TXID,
            _outputKey(TXID)
        );
        verifier.configure(VKEY, publicValues, PROOF);
        vm.warp(live.auctionEndTimestamp);
        vm.roll(block.number + 10_000);
        uint256 winnerBefore = solver.balance;
        uint256 relayerBefore = relayer.balance;

        vm.expectEmit(true, true, false, true, address(swapContract));
        emit SwapSettled(swapId, TXID);
        vm.prank(relayer);
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);

        assertEq(
            solver.balance,
            winnerBefore + live.ethPrincipal + (live.ethPrincipal * BOND_BPS) / 10_000
        );
        assertEq(relayer.balance, relayerBefore);
        assertTrue(swapContract.usedTxid(TXID));
        assertTrue(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
        assertEq(address(swapContract).balance, 0);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.getSwap(swapId);
    }

    function testSettlementRequiresWinningSolver() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        vm.warp(live.auctionEndTimestamp);
        vm.expectRevert(EthXmrIntentSwap.NoWinningSolver.selector);
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);
    }

    function testSettlementTimestampBoundariesHaveNoGapOrOverlap() public {
        (bytes32 first,) = _createAndBid(1 ether, solver);
        EthXmrIntentSwap.LiveSwap memory firstLive = swapContract.getSwap(first);
        _configureProof(first, TXID);
        vm.warp(firstLive.auctionEndTimestamp - 1);
        vm.expectRevert(EthXmrIntentSwap.AuctionNotEnded.selector);
        swapContract.settle(first, TXID, _outputKey(TXID), PROOF);
        vm.warp(firstLive.auctionEndTimestamp);
        swapContract.settle(first, TXID, _outputKey(TXID), PROOF);

        (bytes32 second,) = _createAndBid(1 ether, secondSolver);
        EthXmrIntentSwap.LiveSwap memory secondLive = swapContract.getSwap(second);
        bytes32 secondTxid = bytes32(uint256(TXID) + 1);
        _configureProof(second, secondTxid);
        vm.warp(secondLive.deadlineTimestamp - 1);
        swapContract.settle(second, secondTxid, _outputKey(secondTxid), PROOF);

        (bytes32 third,) = _createAndBid(1 ether, solver);
        EthXmrIntentSwap.LiveSwap memory thirdLive = swapContract.getSwap(third);
        bytes32 thirdTxid = bytes32(uint256(TXID) + 2);
        _configureProof(third, thirdTxid);
        vm.warp(thirdLive.deadlineTimestamp);
        vm.expectRevert(EthXmrIntentSwap.SettlementDeadlineReached.selector);
        swapContract.settle(third, thirdTxid, _outputKey(thirdTxid), PROOF);
        swapContract.expire(third);
    }

    function testNoBidAndWinnerExpirationBoundaries() public {
        (bytes32 noBid, EthXmrIntentSwap.LiveSwap memory noBidLive) = _create(2 ether);
        vm.warp(noBidLive.auctionEndTimestamp - 1);
        vm.expectRevert(EthXmrIntentSwap.AuctionNotEnded.selector);
        swapContract.expire(noBid);
        vm.warp(noBidLive.auctionEndTimestamp);
        uint256 beforeNoBid = user.balance;
        vm.expectEmit(true, false, false, true, address(swapContract));
        emit SwapExpired(noBid);
        swapContract.expire(noBid);
        assertEq(user.balance, beforeNoBid + noBidLive.ethPrincipal);

        (bytes32 withBid, EthXmrIntentSwap.LiveSwap memory bidLive) = _createAndBid(2 ether, solver);
        vm.warp(bidLive.deadlineTimestamp - 1);
        vm.expectRevert(EthXmrIntentSwap.SettlementDeadlineNotReached.selector);
        swapContract.expire(withBid);
        vm.warp(bidLive.deadlineTimestamp);
        uint256 beforeDefault = user.balance;
        swapContract.expire(withBid);
        assertEq(
            user.balance,
            beforeDefault + bidLive.ethPrincipal + (bidLive.ethPrincipal * BOND_BPS) / 10_000
        );
    }

    function testRejectedSettlementPayoutRollsBackEverythingAndRemainsExpirable() public {
        RejectEther rejecting = new RejectEther();
        vm.deal(address(rejecting), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) =
            _createAndBid(4 ether, address(rejecting));
        _configureProof(swapId, TXID);
        vm.warp(live.auctionEndTimestamp);
        uint256 contractBefore = address(swapContract).balance;

        vm.expectRevert(
            abi.encodeWithSelector(
                EthXmrIntentSwap.EthTransferFailed.selector,
                address(rejecting),
                live.ethPrincipal + (live.ethPrincipal * BOND_BPS) / 10_000
            )
        );
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);
        assertFalse(swapContract.usedTxid(TXID));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
        assertEq(swapContract.getSwap(swapId).bestSolver, address(rejecting));
        assertEq(address(swapContract).balance, contractBefore);

        vm.warp(live.deadlineTimestamp);
        swapContract.expire(swapId);
        assertFalse(swapContract.usedTxid(TXID));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
    }

    function testRejectedExpirationRollsBackAndCanBeRetried() public {
        ToggleEtherReceiver rejectingUser = new ToggleEtherReceiver();
        vm.deal(address(rejectingUser), 100 ether);
        vm.prank(address(rejectingUser));
        bytes32 swapId =
            swapContract.createIntent{ value: 3 ether }(recipient, 1_000, 4_000_000, 100, WINDOW);
        EthXmrIntentSwap.LiveSwap memory live = swapContract.getSwap(swapId);
        vm.warp(live.auctionEndTimestamp);
        vm.expectRevert(
            abi.encodeWithSelector(
                EthXmrIntentSwap.EthTransferFailed.selector,
                address(rejectingUser),
                uint256(3 ether)
            )
        );
        swapContract.expire(swapId);
        assertEq(swapContract.getSwap(swapId).user, address(rejectingUser));

        rejectingUser.setReject(false);
        uint256 before = address(rejectingUser).balance;
        swapContract.expire(swapId);
        assertEq(address(rejectingUser).balance, before + 3 ether);
    }

    function testInvalidProofAndStaticcallViolationDoNotMutateState() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _createAndBid(2 ether, solver);
        vm.warp(live.auctionEndTimestamp);
        verifier.setAccept(false);
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);
        assertFalse(swapContract.usedTxid(TXID));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
        assertEq(swapContract.getSwap(swapId).bestSolver, solver);

        MutatingVerifier mutating = new MutatingVerifier();
        EthXmrIntentSwap staticTarget = new EthXmrIntentSwap(
            address(mutating), VKEY, BOND_BPS, AUCTION_SECONDS, MIN_WINDOW, MAX_WINDOW
        );
        vm.prank(user);
        bytes32 staticId =
            staticTarget.createIntent{ value: 1 ether }(recipient, 1_000, 4_000_000, 100, WINDOW);
        uint256 bond = (uint256(1 ether) * BOND_BPS) / 10_000;
        vm.prank(solver);
        staticTarget.placeBid{ value: bond }(staticId, 1_000);
        vm.warp(staticTarget.getSwap(staticId).auctionEndTimestamp);
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        staticTarget.settle(staticId, TXID, _outputKey(TXID), PROOF);
        assertEq(mutating.touched(), 0);
        assertEq(staticTarget.getSwap(staticId).bestSolver, solver);
    }

    function testSettlementRejectsWrongOrShortVerifierSelectorBeforeGatewayCall() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _createAndBid(2 ether, solver);
        bytes memory publicValues = abi.encode(
            swapId,
            recipient,
            live.bestXmrAmount,
            live.minPaymentHeight,
            live.randomxDifficulty,
            TXID,
            _outputKey(TXID)
        );
        bytes memory wrongSelectorProof = hex"5a093a2fdeadbeef";
        verifier.configure(VKEY, publicValues, wrongSelectorProof);
        vm.warp(live.auctionEndTimestamp);

        // The mock verifier would accept this exact proof if it were called.
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swapContract.settle(swapId, TXID, _outputKey(TXID), wrongSelectorProof);

        bytes memory shortProof = hex"4388a2";
        verifier.configure(VKEY, publicValues, shortProof);
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swapContract.settle(swapId, TXID, _outputKey(TXID), shortProof);

        assertFalse(swapContract.usedTxid(TXID));

        assertFalse(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
        assertEq(swapContract.getSwap(swapId).bestSolver, solver);
    }

    function testVerifierLargeReturnSucceedsAndLargeRevertIsNormalized() public {
        LargeReturnVerifier returning = new LargeReturnVerifier();
        EthXmrIntentSwap returnTarget = new EthXmrIntentSwap(
            address(returning), VKEY, BOND_BPS, AUCTION_SECONDS, MIN_WINDOW, MAX_WINDOW
        );
        vm.prank(user);
        bytes32 returnId =
            returnTarget.createIntent{ value: 1 ether }(recipient, 1_000, 4_000_000, 100, WINDOW);
        uint256 bond = (uint256(1 ether) * BOND_BPS) / 10_000;
        vm.prank(solver);
        returnTarget.placeBid{ value: bond }(returnId, 1_000);
        vm.warp(returnTarget.getSwap(returnId).auctionEndTimestamp);
        returnTarget.settle(returnId, TXID, _outputKey(TXID), PROOF);
        assertTrue(returnTarget.usedTxid(TXID));
        assertTrue(returnTarget.usedOutputKey(_outputNullifier(_outputKey(TXID))));

        LargeRevertVerifier reverting = new LargeRevertVerifier();
        EthXmrIntentSwap revertTarget = new EthXmrIntentSwap(
            address(reverting), VKEY, BOND_BPS, AUCTION_SECONDS, MIN_WINDOW, MAX_WINDOW
        );
        vm.prank(user);
        bytes32 revertId =
            revertTarget.createIntent{ value: 1 ether }(recipient, 1_000, 4_000_000, 100, WINDOW);
        bond = (uint256(1 ether) * BOND_BPS) / 10_000;
        vm.prank(solver);
        revertTarget.placeBid{ value: bond }(revertId, 1_000);
        vm.warp(revertTarget.getSwap(revertId).auctionEndTimestamp);
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        revertTarget.settle(revertId, TXID, _outputKey(TXID), PROOF);
        assertEq(revertTarget.getSwap(revertId).bestSolver, solver);
        assertFalse(revertTarget.usedTxid(TXID));
        assertFalse(revertTarget.usedOutputKey(_outputNullifier(_outputKey(TXID))));
    }

    function testSameTxidRaceConsumesOnlyFirstSuccessfulSettlement() public {
        (bytes32 first, EthXmrIntentSwap.LiveSwap memory firstLive) = _createAndBid(2 ether, solver);
        (bytes32 second, EthXmrIntentSwap.LiveSwap memory secondLive) =
            _createAndBid(3 ether, secondSolver);
        vm.warp(
            firstLive.auctionEndTimestamp > secondLive.auctionEndTimestamp
                ? firstLive.auctionEndTimestamp
                : secondLive.auctionEndTimestamp
        );
        _configureProof(first, TXID);
        swapContract.settle(first, TXID, _outputKey(TXID), PROOF);
        _configureProof(second, TXID);
        vm.expectRevert(EthXmrIntentSwap.TransactionAlreadyUsed.selector);
        swapContract.settle(second, TXID, _outputKey(TXID), PROOF);
        assertEq(swapContract.getSwap(second).bestSolver, secondSolver);
    }

    function testFreshTxidCannotReuseSettledOutputButSameAddressCanReceiveFreshOutput() public {
        (bytes32 first, EthXmrIntentSwap.LiveSwap memory firstLive) = _createAndBid(2 ether, solver);
        bytes32 outputKey = _outputKey(TXID);
        _configureProof(first, TXID, outputKey);
        vm.warp(firstLive.auctionEndTimestamp);
        swapContract.settle(first, TXID, outputKey, PROOF);

        (bytes32 second, EthXmrIntentSwap.LiveSwap memory secondLive) =
            _createAndBid(3 ether, secondSolver);
        bytes32 secondTxid = bytes32(uint256(TXID) + 1);
        _configureProof(second, secondTxid, outputKey);
        vm.warp(secondLive.auctionEndTimestamp);
        uint256 winnerBefore = secondSolver.balance;
        uint256 escrowBefore = address(swapContract).balance;

        vm.expectRevert(EthXmrIntentSwap.OutputAlreadyUsed.selector);
        swapContract.settle(second, secondTxid, outputKey, PROOF);
        assertFalse(swapContract.usedTxid(secondTxid));
        assertTrue(swapContract.usedOutputKey(_outputNullifier(outputKey)));
        assertEq(secondSolver.balance, winnerBefore);
        assertEq(address(swapContract).balance, escrowBefore);
        assertEq(swapContract.getSwap(second).recipientAddress, firstLive.recipientAddress);

        bytes32 freshOutputKey = _outputKey(secondTxid);
        _configureProof(second, secondTxid, freshOutputKey);
        swapContract.settle(second, secondTxid, freshOutputKey, PROOF);
        assertTrue(swapContract.usedTxid(secondTxid));
        assertTrue(swapContract.usedOutputKey(_outputNullifier(freshOutputKey)));
        assertEq(address(swapContract).balance, 0);
    }

    function testDifferentRecipientCannotConsumeLiveSwapsOutputKey() public {
        (bytes32 victim, EthXmrIntentSwap.LiveSwap memory victimLive) =
            _createAndBid(3 ether, solver);
        bytes memory attackerRecipient = bytes(
            "4AdjxfpurQh3jkGXBaUCK19GEkqd6h4AfeYK9bfu4JT9eRNGSunPdhd43yGQYLWKxshBnnq8nRkFfPcUwfqpihwJM2iZnGr"
        );
        vm.prank(user);
        bytes32 attacker = swapContract.createIntent{ value: 1 ether }(
            attackerRecipient, 1_000, 4_000_000, 100, WINDOW
        );
        vm.prank(secondSolver);
        swapContract.placeBid{ value: (uint256(1 ether) * BOND_BPS) / 10_000 }(attacker, 1_000);
        vm.warp(swapContract.getSwap(attacker).auctionEndTimestamp);

        bytes32 outputKey = _outputKey(TXID);
        bytes32 attackerTxid = bytes32(uint256(TXID) + 1);
        bytes32 attackerNullifier = keccak256(abi.encode(attackerRecipient, outputKey));
        bytes32 victimNullifier = _outputNullifier(outputKey);
        assertNotEq(attackerNullifier, victimNullifier);

        // The mock isolates settlement ordering for two proof-bound recipients.
        _configureProof(attacker, attackerTxid, outputKey);
        swapContract.settle(attacker, attackerTxid, outputKey, PROOF);
        assertTrue(swapContract.usedOutputKey(attackerNullifier));
        assertFalse(swapContract.usedOutputKey(victimNullifier));
        assertFalse(swapContract.usedOutputKey(outputKey));
        assertEq(swapContract.getSwap(victim).bestSolver, solver);

        // Transaction IDs remain global even when recipients differ.
        _configureProof(victim, attackerTxid, outputKey);
        vm.expectRevert(EthXmrIntentSwap.TransactionAlreadyUsed.selector);
        swapContract.settle(victim, attackerTxid, outputKey, PROOF);

        _configureProof(victim, TXID, outputKey);
        uint256 winnerBefore = solver.balance;
        swapContract.settle(victim, TXID, outputKey, PROOF);
        assertTrue(swapContract.usedTxid(TXID));
        assertTrue(swapContract.usedOutputKey(victimNullifier));
        assertTrue(swapContract.usedOutputKey(attackerNullifier));
        assertEq(
            solver.balance,
            winnerBefore + victimLive.ethPrincipal + (victimLive.ethPrincipal * BOND_BPS) / 10_000
        );
        assertEq(address(swapContract).balance, 0);
    }

    function testOutputKeyIsBoundToProofAndFailedAttemptDoesNotConsumeEitherKey() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _createAndBid(2 ether, solver);
        bytes32 outputKey = _outputKey(TXID);
        bytes32 forgedOutputKey = bytes32(uint256(outputKey) ^ 1);
        _configureProof(swapId, TXID, outputKey);
        vm.warp(live.auctionEndTimestamp);

        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swapContract.settle(swapId, TXID, forgedOutputKey, PROOF);
        assertFalse(swapContract.usedTxid(TXID));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(outputKey)));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(forgedOutputKey)));

        swapContract.settle(swapId, TXID, outputKey, PROOF);
        assertTrue(swapContract.usedTxid(TXID));
        assertTrue(swapContract.usedOutputKey(_outputNullifier(outputKey)));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(forgedOutputKey)));
    }

    function testMissingAndDeletedIdsAreRejectedUniformly() public {
        bytes32 missing = bytes32(uint256(999));
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.getSwap(missing);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.placeBid(missing, 1);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.settle(missing, TXID, _outputKey(TXID), PROOF);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.expire(missing);

        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        vm.warp(live.auctionEndTimestamp);
        swapContract.expire(swapId);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swapContract.expire(swapId);
    }

    function testForcedEtherRemainsUnallocatedSurplus() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        vm.deal(address(swapContract), address(swapContract).balance + 5 ether);
        assertEq(address(swapContract).balance, 6 ether);
        vm.warp(live.auctionEndTimestamp);
        swapContract.expire(swapId);
        assertEq(address(swapContract).balance, 5 ether);
    }

    function testEveryMutatingEntryPointSharesGuardDuringTerminalTransfer() public {
        for (uint8 action = 0; action < 4; ++action) {
            ReenteringReceiver receiver = new ReenteringReceiver(swapContract);
            receiver.setAction(action);
            vm.deal(address(receiver), 100 ether);
            (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) =
                _createAndBid(1 ether, address(receiver));
            _configureProof(swapId, bytes32(uint256(TXID) + action));
            vm.warp(live.auctionEndTimestamp);
            swapContract.settle(
                swapId,
                bytes32(uint256(TXID) + action),
                _outputKey(bytes32(uint256(TXID) + action)),
                PROOF
            );
        }
    }

    function testEveryMutatingEntryPointSharesGuardDuringExpirationTransfer() public {
        for (uint8 action = 0; action < 4; ++action) {
            ReenteringReceiver receiver = new ReenteringReceiver(swapContract);
            receiver.setAction(action);
            vm.deal(address(receiver), 100 ether);
            vm.prank(address(receiver));
            bytes32 swapId = swapContract.createIntent{ value: 1 ether }(
                recipient, 1_000, 4_000_000, 100, WINDOW
            );
            EthXmrIntentSwap.LiveSwap memory live = swapContract.getSwap(swapId);
            vm.warp(live.auctionEndTimestamp);
            uint256 before = address(receiver).balance;
            swapContract.expire(swapId);
            assertEq(address(receiver).balance, before + 1 ether);
        }
    }

    function testEveryMutatingEntryPointSharesGuardDuringReplacementRefund() public {
        for (uint8 action = 0; action < 4; ++action) {
            ReenteringReceiver receiver = new ReenteringReceiver(swapContract);
            receiver.setAction(action);
            vm.deal(address(receiver), 100 ether);
            (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
            uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
            vm.prank(address(receiver));
            swapContract.placeBid{ value: bond }(swapId, 1_000);
            uint256 before = address(receiver).balance;
            vm.prank(secondSolver);
            swapContract.placeBid{ value: bond }(swapId, 1_001);
            assertEq(address(receiver).balance, before + bond, "refund callback failed");
        }
    }

    function testTerminalCleanupOutOfGasRollsBackThenHighGasRetryCommits() public {
        CleanupStarvingReceiver receiver = new CleanupStarvingReceiver();
        vm.deal(address(receiver), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) =
            _createAndBid(1 ether, address(receiver));
        _configureProof(swapId, TXID);
        vm.warp(live.auctionEndTimestamp);
        uint256 receiverBefore = address(receiver).balance;
        bytes memory callData =
            abi.encodeCall(swapContract.settle, (swapId, TXID, _outputKey(TXID), PROOF));

        (bool lowGasSuccess,) = address(swapContract).call{ gas: 80_000 }(callData);
        assertFalse(lowGasSuccess);
        assertEq(address(receiver).balance, receiverBefore);
        assertFalse(swapContract.usedTxid(TXID));
        assertFalse(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
        assertEq(swapContract.getSwap(swapId).bestSolver, address(receiver));

        (bool success,) = address(swapContract).call{ gas: 1_000_000 }(callData);
        assertTrue(success);
        assertEq(
            address(receiver).balance,
            receiverBefore + live.ethPrincipal + (live.ethPrincipal * BOND_BPS) / 10_000
        );
        assertTrue(swapContract.usedTxid(TXID));
        assertTrue(swapContract.usedOutputKey(_outputNullifier(_outputKey(TXID))));
    }

    function testGasBurningRefundCannotVetoReplacement() public {
        GasBurningReceiver burner = new GasBurningReceiver();
        vm.deal(address(burner), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.prank(address(burner));
        swapContract.placeBid{ value: bond }(swapId, 1_000);
        vm.prank(secondSolver);
        swapContract.placeBid{ value: bond }(swapId, 1_001);
        assertEq(swapContract.getSwap(swapId).bestSolver, secondSolver);
        assertEq(address(swapContract).balance, live.ethPrincipal + 2 * bond);
    }

    function testUnderGassedReplacementRevertsBeforeRefundAndWellFundedCallDeliversAllowance()
        public
    {
        RefundGasRecorder recorder = new RefundGasRecorder();
        vm.deal(address(recorder), 100 ether);
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.prank(address(recorder));
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        bytes memory callData = abi.encodeCall(swapContract.placeBid, (swapId, uint64(1_001)));
        vm.recordLogs();
        vm.prank(secondSolver);
        (bool lowGasSuccess, bytes memory lowGasReturn) =
            address(swapContract).call{ value: bond, gas: 100_000 }(callData);
        assertFalse(lowGasSuccess);
        assertEq(lowGasReturn.length, 68);
        bytes4 selector;
        uint256 available;
        uint256 required;
        assembly ("memory-safe") {
            selector := mload(add(lowGasReturn, 32))
            available := mload(add(lowGasReturn, 36))
            required := mload(add(lowGasReturn, 68))
        }
        assertEq(selector, EthXmrIntentSwap.InsufficientGasForRefund.selector);
        assertLt(available, swapContract.MIN_GAS_BEFORE_REFUND());
        assertEq(required, swapContract.MIN_GAS_BEFORE_REFUND());
        assertEq(vm.getRecordedLogs().length, 0);
        assertEq(swapContract.getSwap(swapId).bestSolver, address(recorder));

        vm.recordLogs();
        vm.prank(secondSolver);
        (bool success,) = address(swapContract).call{ value: bond, gas: 300_000 }(callData);
        assertTrue(success);
        Vm.Log[] memory logs = vm.getRecordedLogs();
        bytes32 signature = keccak256("GasReceived(uint256,uint256)");
        bool found;
        for (uint256 i = 0; i < logs.length; ++i) {
            if (logs[i].emitter == address(recorder) && logs[i].topics[0] == signature) {
                (uint256 gasAtEntry, uint256 amount) = abi.decode(logs[i].data, (uint256, uint256));
                assertGe(gasAtEntry, 10_000);
                assertEq(amount, bond);
                found = true;
            }
        }
        assertTrue(found);
    }

    function testColdEmptyIncumbentReceivesRefundAtMaximumApplicableCallCost() public {
        address emptyIncumbent = makeAddr("empty-incumbent");
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        vm.deal(emptyIncumbent, bond);
        vm.prank(emptyIncumbent);
        swapContract.placeBid{ value: bond }(swapId, 1_000);
        assertEq(emptyIncumbent.balance, 0);
        assertEq(emptyIncumbent.code.length, 0);

        vm.cool(emptyIncumbent);
        vm.prank(secondSolver);
        swapContract.placeBid{ value: bond }(swapId, 1_001);
        assertEq(emptyIncumbent.balance, bond);
        assertEq(swapContract.getSwap(swapId).bestSolver, secondSolver);
    }

    function testAllDecisionsIgnoreBlockNumberAndPermitRepeatedOrJumpingTimestamps() public {
        (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live) = _create(1 ether);
        uint256 bond = (live.ethPrincipal * BOND_BPS) / 10_000;
        uint256 timestamp = block.timestamp;
        vm.roll(type(uint64).max);
        assertEq(block.timestamp, timestamp);
        vm.prank(solver);
        swapContract.placeBid{ value: bond }(swapId, 1_000);

        _configureProof(swapId, TXID);
        vm.roll(1);
        vm.expectRevert(EthXmrIntentSwap.AuctionNotEnded.selector);
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);
        vm.warp(live.auctionEndTimestamp);
        vm.roll(1);
        swapContract.settle(swapId, TXID, _outputKey(TXID), PROOF);
    }

    function testFuzzBidBondUsesFloorDivision(uint128 principal, uint32 bps) public {
        principal = uint128(bound(principal, 1, type(uint128).max));
        bps = uint32(bound(bps, 1, type(uint32).max));
        EthXmrIntentSwap target = new EthXmrIntentSwap(address(verifier), VKEY, bps, 1, 1, 1);
        vm.deal(user, principal);
        vm.prank(user);
        bytes32 swapId = target.createIntent{ value: principal }(recipient, 1_000, 1, 1, 1);
        uint256 expected = (uint256(principal) * bps) / 10_000;

        vm.deal(solver, expected + 1);
        vm.prank(solver);
        vm.expectRevert(
            abi.encodeWithSelector(EthXmrIntentSwap.IncorrectBond.selector, expected, expected + 1)
        );
        target.placeBid{ value: expected + 1 }(swapId, 1_000);

        vm.prank(solver);
        target.placeBid{ value: expected }(swapId, 1_000);
        assertEq(target.getSwap(swapId).bestSolver, solver);
    }

    function _create(uint256 principal)
        internal
        returns (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live)
    {
        vm.prank(user);
        swapId = swapContract.createIntent{ value: principal }(
            recipient, 1_000, 4_000_000, 100, WINDOW
        );
        live = swapContract.getSwap(swapId);
    }

    function _createAndBid(uint256 principal, address bidder)
        internal
        returns (bytes32 swapId, EthXmrIntentSwap.LiveSwap memory live)
    {
        (swapId, live) = _create(principal);
        uint256 bond = (principal * BOND_BPS) / 10_000;
        vm.prank(bidder);
        swapContract.placeBid{ value: bond }(swapId, 1_000);
        live = swapContract.getSwap(swapId);
    }

    function _outputKey(bytes32 txid) internal pure returns (bytes32) {
        return keccak256(abi.encode("output", txid));
    }

    function _outputNullifier(bytes32 outputKey) internal view returns (bytes32) {
        return keccak256(abi.encode(recipient, outputKey));
    }

    function _configureProof(bytes32 swapId, bytes32 txid) internal {
        _configureProof(swapId, txid, _outputKey(txid));
    }

    function _configureProof(bytes32 swapId, bytes32 txid, bytes32 outputKey) internal {
        EthXmrIntentSwap.LiveSwap memory live = swapContract.getSwap(swapId);
        verifier.configure(
            VKEY,
            abi.encode(
                swapId,
                live.recipientAddress,
                live.bestXmrAmount,
                live.minPaymentHeight,
                live.randomxDifficulty,
                txid,
                outputKey
            ),
            PROOF
        );
    }
}
