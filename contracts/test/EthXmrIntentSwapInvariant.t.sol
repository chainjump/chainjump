// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { StdInvariant } from "forge-std/StdInvariant.sol";
import { Test } from "forge-std/Test.sol";
import { EthXmrIntentSwap } from "../src/EthXmrIntentSwap.sol";
import { MockSP1Verifier } from "./mocks/SwapMocks.sol";

contract SwapHandler is Test {
    bytes32 internal constant VKEY = bytes32(uint256(0x1234));
    bytes internal constant RECIPIENT = bytes(
        "4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra"
    );
    bytes internal constant PROOF = hex"4388a21cdeadbeef";

    EthXmrIntentSwap public immutable target;
    MockSP1Verifier public immutable verifier;
    bytes32[] internal _ids;
    address[4] internal _actors;
    uint256 internal _settlementNonce;

    constructor(EthXmrIntentSwap target_, MockSP1Verifier verifier_) {
        target = target_;
        verifier = verifier_;
        _actors = [
            address(0x1000000000000000000000000000000000000001),
            address(0x2000000000000000000000000000000000000002),
            address(0x3000000000000000000000000000000000000003),
            address(0x4000000000000000000000000000000000000004)
        ];
        for (uint256 i = 0; i < _actors.length; ++i) {
            vm.deal(_actors[i], 1_000_000 ether);
        }
    }

    function create(uint256 actorSeed, uint256 principalSeed, uint256 windowSeed) external {
        if (_ids.length >= 64) return;
        address actor = _actor(actorSeed);
        uint256 principal = bound(principalSeed, 1, 10 ether);
        uint32 window = uint32(bound(windowSeed, 120, 3_600));
        vm.prank(actor);
        bytes32 swapId =
            target.createIntent{ value: principal }(RECIPIENT, 1_000, 4_000_000, 100, window);
        _ids.push(swapId);
    }

    function bid(uint256 idSeed, uint256 actorSeed, uint256 incrementSeed) external {
        if (_ids.length == 0) return;
        bytes32 swapId = _ids[idSeed % _ids.length];
        try target.getSwap(swapId) returns (EthXmrIntentSwap.LiveSwap memory live) {
            if (live.bestXmrAmount == type(uint64).max) return;
            // forge-lint: disable-next-line(block-timestamp)
            if (block.timestamp >= live.auctionEndTimestamp) return;
            uint64 room = type(uint64).max - live.bestXmrAmount;
            uint64 increment = uint64(bound(incrementSeed, 1, room > 10_000 ? 10_000 : room));
            uint64 quote = live.bestXmrAmount + increment;
            uint256 bond = target.solverBond(live.ethPrincipal);
            vm.prank(_actor(actorSeed));
            target.placeBid{ value: bond }(swapId, quote);
        } catch { }
    }

    function settle(uint256 idSeed, uint256 relayerSeed) external {
        if (_ids.length == 0) return;
        bytes32 swapId = _ids[idSeed % _ids.length];
        try target.getSwap(swapId) returns (EthXmrIntentSwap.LiveSwap memory live) {
            bool noWinner = live.bestSolver == address(0);
            // forge-lint: disable-next-line(block-timestamp)
            bool beforeAuctionEnd = block.timestamp < live.auctionEndTimestamp;
            // forge-lint: disable-next-line(block-timestamp)
            bool atOrAfterDeadline = block.timestamp >= live.deadlineTimestamp;
            if (noWinner || beforeAuctionEnd || atOrAfterDeadline) return;
            bytes32 txid = keccak256(abi.encode(++_settlementNonce, swapId));
            verifier.configure(
                VKEY,
                abi.encode(
                    swapId,
                    live.recipientAddress,
                    live.bestXmrAmount,
                    live.minPaymentHeight,
                    live.randomxDifficulty,
                    txid
                ),
                PROOF
            );
            vm.prank(_actor(relayerSeed));
            target.settle(swapId, txid, PROOF);
        } catch { }
    }

    function expire(uint256 idSeed, uint256 callerSeed) external {
        if (_ids.length == 0) return;
        bytes32 swapId = _ids[idSeed % _ids.length];
        try target.getSwap(swapId) returns (EthXmrIntentSwap.LiveSwap memory live) {
            if (live.bestSolver == address(0)) {
                // forge-lint: disable-next-line(block-timestamp)
                if (block.timestamp < live.auctionEndTimestamp) return;
            } else {
                // forge-lint: disable-next-line(block-timestamp)
                if (block.timestamp < live.deadlineTimestamp) return;
            }

            vm.prank(_actor(callerSeed));
            target.expire(swapId);
        } catch { }
    }

    function moveTimestamp(uint256 deltaSeed) external {
        vm.warp(block.timestamp + bound(deltaSeed, 0, 2 hours));
    }

    function idsLength() external view returns (uint256) {
        return _ids.length;
    }

    function idAt(uint256 index) external view returns (bytes32) {
        return _ids[index];
    }

    function _actor(uint256 seed) internal view returns (address) {
        return _actors[seed % _actors.length];
    }
}

contract EthXmrIntentSwapInvariantTest is StdInvariant, Test {
    MockSP1Verifier internal verifier;
    EthXmrIntentSwap internal swapContract;
    SwapHandler internal handler;

    function setUp() public {
        verifier = new MockSP1Verifier();
        swapContract = new EthXmrIntentSwap(
            address(verifier), bytes32(uint256(0x1234)), 1_500, 60, 120, 7 days
        );
        handler = new SwapHandler(swapContract, verifier);
        targetContract(address(handler));
    }

    function invariant_collateralEqualsAllLiveLiabilities() public view {
        uint256 liabilities;
        uint256 length = handler.idsLength();
        for (uint256 i = 0; i < length; ++i) {
            try swapContract.getSwap(handler.idAt(i)) returns (
                EthXmrIntentSwap.LiveSwap memory live
            ) {
                liabilities += live.ethPrincipal;
                if (live.bestSolver != address(0)) {
                    liabilities += swapContract.solverBond(live.ethPrincipal);
                }
            } catch { }
        }
        assertEq(address(swapContract).balance, liabilities);
    }

    function invariant_counterIsDomainIdCardinality() public view {
        assertEq(swapContract.intentCounter(), handler.idsLength());
    }
}
