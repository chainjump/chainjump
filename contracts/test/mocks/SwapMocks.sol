// SPDX-License-Identifier: MIT
pragma solidity 0.8.35;

import { EthXmrIntentSwap } from "../../src/EthXmrIntentSwap.sol";
import { ISP1Verifier } from "../../src/interfaces/ISP1Verifier.sol";

contract MockSP1Verifier is ISP1Verifier {
    bytes32 public expectedVKey;
    bytes32 public expectedPublicValuesHash;
    bytes32 public expectedProofHash;
    bool public accept = true;

    function configure(bytes32 vkey, bytes memory publicValues, bytes memory proof) external {
        expectedVKey = vkey;
        expectedPublicValuesHash = keccak256(publicValues);
        expectedProofHash = keccak256(proof);
        accept = true;
    }

    function setAccept(bool value) external {
        accept = value;
    }

    function verifyProof(bytes32 vkey, bytes calldata publicValues, bytes calldata proof)
        external
        view
    {
        require(accept, "rejected");
        require(vkey == expectedVKey, "vkey");
        require(keccak256(publicValues) == expectedPublicValuesHash, "public-values");
        require(keccak256(proof) == expectedProofHash, "proof");
    }
}

contract RejectEther {
    receive() external payable {
        revert("reject");
    }
}

contract ToggleEtherReceiver {
    bool public reject = true;

    function setReject(bool value) external {
        reject = value;
    }

    receive() external payable {
        require(!reject, "reject");
    }
}

contract GasBurningReceiver {
    receive() external payable {
        for (;;) { }
    }
}

contract LargeReturnReceiver {
    receive() external payable {
        assembly ("memory-safe") {
            mstore(0x7fe0, 1)
            return(0, 0x8000)
        }
    }
}

contract CleanupStarvingReceiver {
    receive() external payable {
        while (gasleft() > 1_000) { }
    }
}

contract RefundGasRecorder {
    event GasReceived(uint256 gasAtEntry, uint256 amount);

    receive() external payable {
        emit GasReceived(gasleft(), msg.value);
    }
}

contract ReenteringReceiver {
    EthXmrIntentSwap public immutable target;
    uint8 public action;

    constructor(EthXmrIntentSwap target_) {
        target = target_;
    }

    function setAction(uint8 action_) external {
        action = action_;
    }

    receive() external payable {
        bytes memory callData;
        if (action == 0) {
            callData = abi.encodeCall(
                target.createIntent, (new bytes(95), uint64(1), uint64(1), uint128(1), uint32(120))
            );
        } else if (action == 1) {
            callData = abi.encodeCall(target.placeBid, (bytes32(0), uint64(1)));
        } else if (action == 2) {
            callData = abi.encodeCall(target.settle, (bytes32(0), bytes32(0), bytes("")));
        } else {
            callData = abi.encodeCall(target.expire, (bytes32(0)));
        }
        (bool success, bytes memory returnData) = address(target).call(callData);
        require(!success && returnData.length == 4, "unexpected reentry result");
        // The length check proves that this comparison consumes the complete revert payload.
        // forge-lint: disable-next-line(unsafe-typecast)
        bytes4 selector = bytes4(returnData);
        require(selector == EthXmrIntentSwap.Reentrancy.selector, "unexpected reentry result");
    }
}

contract MutatingVerifier {
    uint256 public touched;

    function verifyProof(bytes32, bytes calldata, bytes calldata) external {
        touched = 1;
    }
}

contract LargeReturnVerifier {
    function verifyProof(bytes32, bytes calldata, bytes calldata) external pure {
        assembly ("memory-safe") {
            mstore(0x7fe0, 1)
            return(0, 0x8000)
        }
    }
}

contract LargeRevertVerifier {
    function verifyProof(bytes32, bytes calldata, bytes calldata) external pure {
        assembly ("memory-safe") {
            mstore(0x7fe0, 1)
            revert(0, 0x8000)
        }
    }
}
