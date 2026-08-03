// SPDX-License-Identifier: GPL-3.0-only
pragma solidity 0.8.35;

import { Test } from "forge-std/Test.sol";
import { DeployEthXmrIntentSwap } from "../script/DeployEthXmrIntentSwap.s.sol";
import { EthXmrIntentSwap } from "../src/EthXmrIntentSwap.sol";

contract DeployEthXmrIntentSwapTest is Test {
    address internal constant GATEWAY = 0x397A5f7f3dBd538f23DE225B51f532c34448dA9B;
    bytes32 internal constant VKEY = bytes32(uint256(0x1234));

    DeployEthXmrIntentSwap internal script;

    function setUp() public {
        script = new DeployEthXmrIntentSwap();
        vm.chainId(1);
        vm.etch(GATEWAY, hex"00");
    }

    function testRejectsNonMainnetDeployment() public {
        _setValidEnvironment();
        vm.chainId(31_337);
        vm.expectRevert(
            abi.encodeWithSelector(DeployEthXmrIntentSwap.EthereumMainnetOnly.selector, 31_337)
        );
        script.run();
    }

    function testRejectsZeroPrivateKey() public {
        _setValidEnvironment();
        vm.setEnv("DEPLOYER_PRIVATE_KEY", "0");
        vm.expectRevert(DeployEthXmrIntentSwap.InvalidPrivateKey.selector);
        script.run();
    }

    function testRejectsUint32EnvironmentOverflow() public {
        _setValidEnvironment();
        uint256 tooLarge = uint256(type(uint32).max) + 1;
        vm.setEnv("CHAINJUMP_BOND_BPS", vm.toString(tooLarge));
        vm.expectRevert(
            abi.encodeWithSelector(
                DeployEthXmrIntentSwap.EnvironmentValueDoesNotFitUint32.selector,
                "CHAINJUMP_BOND_BPS",
                tooLarge
            )
        );
        script.run();
    }

    function testDeploysExactMainnetConfiguration() public {
        _setValidEnvironment();
        EthXmrIntentSwap deployed = script.run();
        assertEq(deployed.SP1_VERIFIER(), GATEWAY);
        assertEq(deployed.SP1_VERIFIER_SELECTOR(), bytes4(0x4388a21c));
        assertEq(deployed.PROGRAM_VKEY(), VKEY);
        assertEq(deployed.BOND_BPS(), 1_500);
        assertEq(deployed.AUCTION_SECONDS(), 60);
        assertEq(deployed.MIN_SETTLEMENT_WINDOW_SECONDS(), 120);
        assertEq(deployed.MAX_SETTLEMENT_WINDOW_SECONDS(), 3_600);
    }

    function _setValidEnvironment() internal {
        vm.setEnv("DEPLOYER_PRIVATE_KEY", "1");
        vm.setEnv("CHAINJUMP_PROGRAM_VKEY", vm.toString(VKEY));
        vm.setEnv("CHAINJUMP_BOND_BPS", "1500");
        vm.setEnv("CHAINJUMP_AUCTION_SECONDS", "60");
        vm.setEnv("CHAINJUMP_MIN_SETTLEMENT_WINDOW_SECONDS", "120");
        vm.setEnv("CHAINJUMP_MAX_SETTLEMENT_WINDOW_SECONDS", "3600");
    }
}
