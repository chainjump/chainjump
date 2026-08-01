// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Script } from "forge-std/Script.sol";
import { EthXmrIntentSwap } from "../src/EthXmrIntentSwap.sol";

/// @notice Mainnet deployment entry point. All economic choices and the final
///         reproducible guest vkey must be supplied explicitly by the deployer.
contract DeployEthXmrIntentSwap is Script {
    address internal constant ETHEREUM_MAINNET_SP1_GROTH16_GATEWAY =
        0x397A5f7f3dBd538f23DE225B51f532c34448dA9B;

    error EthereumMainnetOnly(uint256 actualChainId);
    error InvalidPrivateKey();
    error EnvironmentValueDoesNotFitUint32(string name, uint256 value);

    function run() external returns (EthXmrIntentSwap deployed) {
        if (block.chainid != 1) revert EthereumMainnetOnly(block.chainid);

        uint256 deployerPrivateKey = vm.envUint("DEPLOYER_PRIVATE_KEY");
        if (deployerPrivateKey == 0) revert InvalidPrivateKey();
        bytes32 programVKey = vm.envBytes32("CHAINJUMP_PROGRAM_VKEY");
        uint32 bondBps = _envUint32("CHAINJUMP_BOND_BPS");
        uint32 auctionSeconds = _envUint32("CHAINJUMP_AUCTION_SECONDS");
        uint32 minimumWindow = _envUint32("CHAINJUMP_MIN_SETTLEMENT_WINDOW_SECONDS");
        uint32 maximumWindow = _envUint32("CHAINJUMP_MAX_SETTLEMENT_WINDOW_SECONDS");

        vm.startBroadcast(deployerPrivateKey);
        deployed = new EthXmrIntentSwap(
            ETHEREUM_MAINNET_SP1_GROTH16_GATEWAY,
            programVKey,
            bondBps,
            auctionSeconds,
            minimumWindow,
            maximumWindow
        );
        vm.stopBroadcast();
    }

    function _envUint32(string memory name) internal view returns (uint32 value) {
        uint256 wide = vm.envUint(name);
        if (wide > type(uint32).max) revert EnvironmentValueDoesNotFitUint32(name, wide);
        // The preceding branch proves this narrowing is lossless.
        // forge-lint: disable-next-line(unsafe-typecast)
        value = uint32(wide);
    }
}
