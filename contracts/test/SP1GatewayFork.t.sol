// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Test } from "forge-std/Test.sol";
import { EthXmrIntentSwap, ISP1Verifier } from "../src/EthXmrIntentSwap.sol";

/// @notice Optional read-only Ethereum-mainnet integration tests for current
///         and historical Chainjump proofs.
/// @dev Current evidence exercises recipient-bound settlement. Historical
///      proofs also check rejection of journals without authenticated output keys.
contract SP1GatewayForkTest is Test {
    address internal constant GROTH16_GATEWAY = 0x397A5f7f3dBd538f23DE225B51f532c34448dA9B;
    bytes32 internal constant FIXTURE_SWAP_ID =
        0x1111111111111111111111111111111111111111111111111111111111111111;
    bytes32 internal constant FIXTURE_TXID =
        0x0cfc3ad2143a52abf08b2c11b645d30eb01b58bafd2726c6703ed1991c098a92;
    bytes32 internal constant PREVIOUS_FIXTURE_TXID =
        0xc7b13e0d631aff8703800499402ac2b8920c8e9e9653054a6630ba788a5143e6;
    bytes32 internal constant HISTORICAL_CHAINJUMP_PARENT_VKEY =
        0x00a52d9a646c0278860d0999fde491673e9990c57a9d7d7c478dbed5bd5e0da2;
    bytes32 internal constant PREVIOUS_CHAINJUMP_PARENT_VKEY =
        0x001eca13e2d00c9ce40de0137530f493c855e9af202cb22ee6b1f4da52a6006f;
    bytes32 internal constant CURRENT_CHAINJUMP_PARENT_VKEY =
        0x006945b62356b350b569ca073dd722f3987c09f7aa0210aceb8bf592458d0796;
    bytes32 internal constant FIXTURE_OUTPUT_KEY =
        0x9dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256;
    bytes internal constant HISTORICAL_PUBLIC_VALUES =
        hex"111111111111111111111111111111111111111111111111111111111111111100000000000000000000000000000000000000000000000000000000000000c000000000000000000000000000000000000000000000000000000000fa56ea0000000000000000000000000000000000000000000000000000000000002fa90000000000000000000000000000000000000000000000000000000000000000010cfc3ad2143a52abf08b2c11b645d30eb01b58bafd2726c6703ed1991c098a92000000000000000000000000000000000000000000000000000000000000005f3441646a78667075725168336a6b4758426155434b313947456b7164366834416665594b39626675344a543965524e4753756e506468643433794751594c574b787368426e6e71386e526b4666506355776671706968774a4d32695a6e477200";
    bytes internal constant PREVIOUS_PUBLIC_VALUES =
        hex"111111111111111111111111111111111111111111111111111111111111111100000000000000000000000000000000000000000000000000000000000000c000000000000000000000000000000000000000000000000000000000fa56ea0000000000000000000000000000000000000000000000000000000000002fa9000000000000000000000000000000000000000000000000000000000000000001c7b13e0d631aff8703800499402ac2b8920c8e9e9653054a6630ba788a5143e6000000000000000000000000000000000000000000000000000000000000005f3441646a78667075725168336a6b4758426155434b313947456b7164366834416665594b39626675344a543965524e4753756e506468643433794751594c574b787368426e6e71386e526b4666506355776671706968774a4d32695a6e477200";
    bytes internal constant HISTORICAL_PROOF =
        hex"4388a21c0000000000000000000000000000000000000000000000000000000000000000002f850ee998974d6cc00e50cd0814b098c05bfade466d28573240d057f253520000000000000000000000000000000000000000000000000000000000000000127cad5430aae9e3c7bb7e9e0d9ddf096da0996e08955ece0b8322bb1192465406e0233d00bdf6f703131855c12f51b37fe4089a14527632e7f29a34184418161e34b03f31164c8a0d7a256f59704f913e6160d3c3bccb8c5dd5b32f19f7815e263292f98c704eac5fd029755881476377ad225cd6d71ac30d27cb8711d3f7711114d38e79385af6e5f35e6fb254dc8b9f8db23c4214fd555fe1d72143b70df80a18f01d2189180a644aac94f2aa1641835dd1e6aaa6b568eedb5388786dbc312c822eebd5475fe6153a50d883d39f13a7a12cf934686d61c0aa978a041f0c5010eeeb2295fec1dc9a06d5c26f25d193c947fbe143c1479b0941960c5748a429";
    bytes internal constant PREVIOUS_PROOF =
        hex"4388a21c0000000000000000000000000000000000000000000000000000000000000000002f850ee998974d6cc00e50cd0814b098c05bfade466d28573240d057f2535200000000000000000000000000000000000000000000000000000000000000001f57c739bf71ffe29e1adee607058c8a34dc8116a766bcdd172919ef17583631131fbecd45cb4a84860243baddf65cd71823a4a858e8efe7d629315c19e4daa823e7a142c4b2268c0c28ff40d22eea7e99338d750888263996706c00ca63235510965e612f2ee39d5b78aac98aefcd8287621056ec64294b41de24f8759bae282366fb4b9379aa40d25c37b0e5ccaf712e515e8d381a887db0c836b8194a227b0c9bd3f65c963126f07f24ca36abcf2670b33b19ff6055797a5de8692de3258a00cc7bafd03a61084a2c66c7a086129cfd2084a98cbde30674f6324af81c4c280f3a09591d5e7b67361bb197d797d25bbb68989e2b5947013faca28573a53c60";

    function testEthereumMainnetGatewayAcceptsHistoricalSP1Proof() public {
        _selectMainnetFork();
        ISP1Verifier(GROTH16_GATEWAY)
            .verifyProof(
                HISTORICAL_CHAINJUMP_PARENT_VKEY, HISTORICAL_PUBLIC_VALUES, HISTORICAL_PROOF
            );
    }

    function testEthereumMainnetGatewayAcceptsPreviousReleaseSP1Proof() public {
        _selectMainnetFork();
        ISP1Verifier(GROTH16_GATEWAY)
            .verifyProof(PREVIOUS_CHAINJUMP_PARENT_VKEY, PREVIOUS_PUBLIC_VALUES, PREVIOUS_PROOF);
    }

    function testProductionSettlementRejectsHistoricalJournalWithoutOutputKey() public {
        _testProductionSettlement(HISTORICAL_CHAINJUMP_PARENT_VKEY, FIXTURE_TXID, HISTORICAL_PROOF);
    }

    function testProductionSettlementRejectsPreviousReleaseJournalWithoutOutputKey() public {
        _testProductionSettlement(
            PREVIOUS_CHAINJUMP_PARENT_VKEY, PREVIOUS_FIXTURE_TXID, PREVIOUS_PROOF
        );
    }

    function testEthereumMainnetGatewayAcceptsCurrentReleaseSP1Proof() public {
        _selectMainnetFork();
        bytes memory publicValues = abi.encode(
            FIXTURE_SWAP_ID,
            _currentRecipient(),
            uint64(4_200_000_000),
            uint64(3_123_456),
            uint128(1),
            PREVIOUS_FIXTURE_TXID,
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
        swap.settle(FIXTURE_SWAP_ID, PREVIOUS_FIXTURE_TXID, wrongOutputKey, proof);
        assertFalse(swap.usedTxid(PREVIOUS_FIXTURE_TXID));
        assertFalse(swap.usedOutputKey(keccak256(abi.encode(recipient, wrongOutputKey))));
        assertFalse(swap.usedOutputKey(nullifier));
        assertEq(swap.getSwap(FIXTURE_SWAP_ID).bestSolver, winner);
        assertEq(winner.balance, winnerBalanceBefore);
        assertEq(address(swap).balance, initialContractBalance + principal + bond);

        swap.settle(FIXTURE_SWAP_ID, PREVIOUS_FIXTURE_TXID, FIXTURE_OUTPUT_KEY, proof);
        assertTrue(swap.usedTxid(PREVIOUS_FIXTURE_TXID));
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
        string memory path = string.concat("evidence/sp1-6.10.0-network-proof/", filename);
        bytes memory value = vm.parseBytes(vm.readLine(path));
        vm.closeFile(path);
        return value;
    }

    function _testProductionSettlement(bytes32 vkey, bytes32 txid, bytes memory proof) internal {
        _selectMainnetFork();
        EthXmrIntentSwap swap = new EthXmrIntentSwap(GROTH16_GATEWAY, vkey, 1_000, 60, 60, 3_600);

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

        uint256 bond = (principal * swap.BOND_BPS()) / 10_000;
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
        bytes32 outputKey = 0x9dca9c06dd993da5bd9b83bb90187e0980511ea4d0cce411469c1d1e4702b256;
        // A valid legacy proof cannot authorize an unauthenticated output key.
        vm.expectRevert(EthXmrIntentSwap.ProofVerificationFailed.selector);
        swap.settle(FIXTURE_SWAP_ID, txid, outputKey, proof);

        assertEq(winner.balance, winnerBalanceBefore);
        assertFalse(swap.usedTxid(txid));
        assertFalse(swap.usedOutputKey(keccak256(abi.encode(recipient, outputKey))));
        assertEq(swap.getSwap(FIXTURE_SWAP_ID).bestSolver, winner);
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
