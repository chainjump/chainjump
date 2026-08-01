// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Test } from "forge-std/Test.sol";
import { EthXmrIntentSwap } from "../src/EthXmrIntentSwap.sol";
import { ISP1Verifier } from "../src/interfaces/ISP1Verifier.sol";

/// @notice Optional read-only Ethereum-mainnet integration test for the
///         historical Chainjump proof retained under `evidence/network-proof`.
/// @dev That proof predates the current guest identity. It remains useful for
///      checking the pinned gateway and the production settlement integration.
contract SP1GatewayForkTest is Test {
    address internal constant GROTH16_GATEWAY = 0x397A5f7f3dBd538f23DE225B51f532c34448dA9B;
    bytes32 internal constant FIXTURE_SWAP_ID =
        0x1111111111111111111111111111111111111111111111111111111111111111;
    bytes32 internal constant FIXTURE_TXID =
        0x0cfc3ad2143a52abf08b2c11b645d30eb01b58bafd2726c6703ed1991c098a92;
    bytes32 internal constant HISTORICAL_CHAINJUMP_PARENT_VKEY =
        0x00a52d9a646c0278860d0999fde491673e9990c57a9d7d7c478dbed5bd5e0da2;
    bytes internal constant PUBLIC_VALUES =
        hex"111111111111111111111111111111111111111111111111111111111111111100000000000000000000000000000000000000000000000000000000000000c000000000000000000000000000000000000000000000000000000000fa56ea0000000000000000000000000000000000000000000000000000000000002fa90000000000000000000000000000000000000000000000000000000000000000010cfc3ad2143a52abf08b2c11b645d30eb01b58bafd2726c6703ed1991c098a92000000000000000000000000000000000000000000000000000000000000005f3441646a78667075725168336a6b4758426155434b313947456b7164366834416665594b39626675344a543965524e4753756e506468643433794751594c574b787368426e6e71386e526b4666506355776671706968774a4d32695a6e477200";
    bytes internal constant PROOF =
        hex"4388a21c0000000000000000000000000000000000000000000000000000000000000000002f850ee998974d6cc00e50cd0814b098c05bfade466d28573240d057f253520000000000000000000000000000000000000000000000000000000000000000127cad5430aae9e3c7bb7e9e0d9ddf096da0996e08955ece0b8322bb1192465406e0233d00bdf6f703131855c12f51b37fe4089a14527632e7f29a34184418161e34b03f31164c8a0d7a256f59704f913e6160d3c3bccb8c5dd5b32f19f7815e263292f98c704eac5fd029755881476377ad225cd6d71ac30d27cb8711d3f7711114d38e79385af6e5f35e6fb254dc8b9f8db23c4214fd555fe1d72143b70df80a18f01d2189180a644aac94f2aa1641835dd1e6aaa6b568eedb5388786dbc312c822eebd5475fe6153a50d883d39f13a7a12cf934686d61c0aa978a041f0c5010eeeb2295fec1dc9a06d5c26f25d193c947fbe143c1479b0941960c5748a429";

    function testEthereumMainnetGatewayAcceptsHistoricalSP1Proof() public {
        string memory rpcUrl = vm.envOr("ETHEREUM_MAINNET_RPC_URL", string(""));
        vm.skip(bytes(rpcUrl).length == 0, "set ETHEREUM_MAINNET_RPC_URL to run fork test");

        vm.createSelectFork(rpcUrl);
        assertEq(block.chainid, 1);
        assertGt(GROTH16_GATEWAY.code.length, 0);
        ISP1Verifier(GROTH16_GATEWAY)
            .verifyProof(HISTORICAL_CHAINJUMP_PARENT_VKEY, PUBLIC_VALUES, PROOF);
    }

    function testProductionSettlementAcceptsHistoricalProofOnEthereumMainnet() public {
        string memory rpcUrl = vm.envOr("ETHEREUM_MAINNET_RPC_URL", string(""));
        vm.skip(bytes(rpcUrl).length == 0, "set ETHEREUM_MAINNET_RPC_URL to run fork test");

        vm.createSelectFork(rpcUrl);
        EthXmrIntentSwap swap = new EthXmrIntentSwap(
            GROTH16_GATEWAY, HISTORICAL_CHAINJUMP_PARENT_VKEY, 1_000, 60, 60, 3_600
        );

        address user = makeAddr("fixture user");
        address winner = makeAddr("fixture winner");
        uint256 principal = 1 ether;
        bytes memory recipient = bytes(
            "4AdjxfpurQh3jkGXBaUCK19GEkqd6h4AfeYK9bfu4JT9eRNGSunPdhd43yGQYLWKxshBnnq8nRkFfPcUwfqpihwJM2iZnGr"
        );

        vm.deal(user, principal);
        vm.prank(user);
        bytes32 derivedSwapId =
            swap.createIntent{ value: principal }(recipient, 4_200_000_000, 3_123_456, 1, 3_600);

        uint256 bond = swap.solverBond(principal);
        vm.deal(winner, bond);
        vm.prank(winner);
        swap.placeBid{ value: bond }(derivedSwapId, 4_200_000_000);

        // The paid fixture commits a synthetic swap ID, not the address-derived
        // ID of this ephemeral fork deployment. Transplant the otherwise
        // naturally-created record so `settle` reconstructs the proven journal.
        _copyLiveSwapStorage(swap, derivedSwapId, FIXTURE_SWAP_ID);
        EthXmrIntentSwap.LiveSwap memory fixture = swap.getSwap(FIXTURE_SWAP_ID);
        vm.warp(fixture.auctionEndTimestamp);

        uint256 winnerBalanceBefore = winner.balance;
        swap.settle(FIXTURE_SWAP_ID, FIXTURE_TXID, PROOF);

        assertEq(winner.balance, winnerBalanceBefore + principal + bond);
        assertTrue(swap.usedTxid(FIXTURE_TXID));
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swap.getSwap(FIXTURE_SWAP_ID);
    }

    function _copyLiveSwapStorage(EthXmrIntentSwap swap, bytes32 sourceSwapId, bytes32 targetSwapId)
        internal
    {
        // `_liveSwaps` is storage slot 1. Its struct spans six slots, while the
        // 95-byte long-form recipient occupies three slots at keccak(slot + 1).
        uint256 sourceBase = uint256(keccak256(abi.encode(sourceSwapId, uint256(1))));
        uint256 targetBase = uint256(keccak256(abi.encode(targetSwapId, uint256(1))));
        for (uint256 i = 0; i < 6; ++i) {
            vm.store(
                address(swap),
                bytes32(targetBase + i),
                vm.load(address(swap), bytes32(sourceBase + i))
            );
        }

        uint256 sourceRecipient = uint256(keccak256(abi.encode(sourceBase + 1)));
        uint256 targetRecipient = uint256(keccak256(abi.encode(targetBase + 1)));
        for (uint256 i = 0; i < 3; ++i) {
            vm.store(
                address(swap),
                bytes32(targetRecipient + i),
                vm.load(address(swap), bytes32(sourceRecipient + i))
            );
        }
    }
}
