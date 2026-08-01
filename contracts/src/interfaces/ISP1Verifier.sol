// SPDX-License-Identifier: MIT
pragma solidity 0.8.35;

/// @notice Minimal interface implemented by the immutable SP1 verifier gateway.
interface ISP1Verifier {
    function verifyProof(bytes32 programVKey, bytes calldata publicValues, bytes calldata proof)
        external
        view;
}
