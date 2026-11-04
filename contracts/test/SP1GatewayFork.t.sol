// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Test } from "forge-std/Test.sol";
import { EthXmrIntentSwap, ISP1Verifier } from "../src/EthXmrIntentSwap.sol";

/// @notice Optional read-only mainnet tests for the current Chainjump guest.
/// @dev Requires fresh evidence/current-network-proof artifacts for this vkey.
///      The SP1 6.10.0 upgrade has not generated that proof or run these tests.
contract SP1GatewayForkTest is Test {
    address internal constant GROTH16_GATEWAY = 0x397A5f7f3dBd538f23DE225B51f532c34448dA9B;
    bytes32 internal constant FIXTURE_SWAP_ID =
        0x1111111111111111111111111111111111111111111111111111111111111111;
    bytes32 internal constant FIXTURE_TXID =
        0xc7b13e0d631aff8703800499402ac2b8920c8e9e9653054a6630ba788a5143e6;
    bytes32 internal constant CURRENT_CHAINJUMP_PARENT_VKEY =
        0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796;
    bytes32 internal constant FIXTURE_OUTPUT_KEY =
        0x9dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256;

    function testEthereumMainnetGatewayAcceptsCurrentReleaseSP1Proof() public {
        _selectMainnetFork();
        bytes memory publicValues = abi.encode(
            FIXTURE_SWAP_ID,
            _currentRecipient(),
            uint64(4_200_000_000),
            uint64(3_123_456),
            uint128(1),
            FIXTURE_TXID,
            FIXTURE_OUTPUT_KEY
        );
        assertEq(publicValues.length, 352);
        assertEq(_readCurrentEvidence("public-values.hex"), publicValues);
        bytes memory proof = _readCurrentEvidence("proof-evm.hex");
        assertEq(proof.length, 356);
        // Intentionally extract the route prefix after checking the full length.
        // forge-lint: disable-next-line(unsafe-typecast)
        assertEq(bytes4(proof), bytes4(0x4388a21c));
        ISP1Verifier(GROTH16_GATEWAY)
            .verifyProof(CURRENT_CHAINJUMP_PARENT_VKEY, publicValues, proof);
    }

    function testProductionSettlementAcceptsCurrentReleaseAndBindsOutputKey() public {
        _selectMainnetFork();
        EthXmrIntentSwap swap = new EthXmrIntentSwap(
            GROTH16_GATEWAY, CURRENT_CHAINJUMP_PARENT_VKEY, 1_000, 60, 60, 3_600
        );
        // A deterministic CREATE address can already hold ETH on a mainnet
        // fork. Such unallocated surplus is not part of the user's collateral.
        uint256 initialContractBalance = address(swap).balance;
        address user = makeAddr("current fixture user");
        address winner = makeAddr("current fixture winner");
        uint256 principal = 1 ether;
        bytes memory recipient = _currentRecipient();
        vm.deal(user, principal);
        vm.prank(user);
        bytes32 derivedSwapId =
            swap.createIntent{ value: principal }(recipient, 4_200_000_000, 3_123_456, 1, 3_600);
        uint256 bond = (principal * swap.BOND_BPS()) / 10_000;
        vm.deal(winner, bond);
        vm.prank(winner);
        swap.placeBid{ value: bond }(derivedSwapId, 4_200_000_000);

        // The public release fixture has a synthetic ID. Only this ephemeral
        // fork moves the live record to that ID; no on-chain deployment is made.
        _copyLiveSwapStorage(swap, derivedSwapId, FIXTURE_SWAP_ID);
        vm.warp(swap.getSwap(FIXTURE_SWAP_ID).auctionEndTimestamp);
        bytes memory proof = _readCurrentEvidence("proof-evm.hex");
        bytes32 nullifier = keccak256(abi.encode(recipient, FIXTURE_OUTPUT_KEY));
        uint256 winnerBalanceBefore = winner.balance;

        // The real network proof cannot authorize a substituted output key,
        // and a failed verification must preserve the live swap and both maps.
        bytes32 wrongOutputKey = bytes32(uint256(1));
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swap.settle(FIXTURE_SWAP_ID, FIXTURE_TXID, wrongOutputKey, proof);
        assertFalse(swap.usedTxid(FIXTURE_TXID));
        assertFalse(swap.usedOutputKey(keccak256(abi.encode(recipient, wrongOutputKey))));
        assertFalse(swap.usedOutputKey(nullifier));
        assertEq(swap.getSwap(FIXTURE_SWAP_ID).bestSolver, winner);
        assertEq(winner.balance, winnerBalanceBefore);
        assertEq(address(swap).balance, initialContractBalance + principal + bond);

        swap.settle(FIXTURE_SWAP_ID, FIXTURE_TXID, FIXTURE_OUTPUT_KEY, proof);
        assertTrue(swap.usedTxid(FIXTURE_TXID));
        assertTrue(swap.usedOutputKey(nullifier));
        assertFalse(swap.usedOutputKey(FIXTURE_OUTPUT_KEY));
        bytes memory otherRecipient = bytes(
            "4ADT1BtbxqEWeMKp9GgPr2NeyJXXtNxvoDawpyA4WpzFcGcoHUvXeijE66DNfohE9r1bQYaBiQjEtKE7CtkTdLwiDznFzra"
        );
        assertFalse(swap.usedOutputKey(keccak256(abi.encode(otherRecipient, FIXTURE_OUTPUT_KEY))));
        assertEq(winner.balance, winnerBalanceBefore + principal + bond);
        assertEq(address(swap).balance, initialContractBalance);
        vm.expectRevert(EthXmrIntentSwap.SwapNotFound.selector);
        swap.getSwap(FIXTURE_SWAP_ID);
    }

    function _currentRecipient() internal pure returns (bytes memory) {
        return bytes(
            "4AdjxfpurQh3jkGXBaUCK19GEkqd6h4AfeYK9bfu4JT9eRNGSunPdhd43yGQYLWKxshBnnq8nRkFfPcUwfqpihwJM2iZnGr"
        );
    }

    function _readCurrentEvidence(string memory filename) internal returns (bytes memory) {
        string memory path = string.concat("evidence/current-network-proof/", filename);
        bytes memory value = vm.parseBytes(vm.readLine(path));
        vm.closeFile(path);
        return value;
    }

    function _selectMainnetFork() internal {
        string memory rpcUrl = vm.envOr("ETHEREUM_MAINNET_RPC_URL", string(""));
        vm.skip(bytes(rpcUrl).length == 0, "set ETHEREUM_MAINNET_RPC_URL to run fork test");

        uint256 forkBlock = vm.envOr("ETHEREUM_MAINNET_FORK_BLOCK", uint256(0));
        if (forkBlock == 0) vm.createSelectFork(rpcUrl);
        else vm.createSelectFork(rpcUrl, forkBlock);
        assertEq(block.chainid, 1);
        assertGt(GROTH16_GATEWAY.code.length, 0);
    }

    function _copyLiveSwapStorage(EthXmrIntentSwap swap, bytes32 sourceSwapId, bytes32 targetSwapId)
        internal
    {
        // `_liveSwaps` is storage slot 1. Its struct spans seven slots, while the
        // 95-byte long-form recipient occupies three slots at keccak(slot + 1).
        uint256 sourceBase = uint256(keccak256(abi.encode(sourceSwapId, uint256(1))));
        uint256 targetBase = uint256(keccak256(abi.encode(targetSwapId, uint256(1))));
        for (uint256 i = 0; i < 7; ++i) {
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
