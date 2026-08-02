use num_bigint::BigUint;

/// Monero's little-endian, non-truncating target predicate.
///
/// Returns true exactly when `little_endian(hash) * difficulty <= 2^256 - 1`.
/// The statement validator guarantees that `difficulty` is positive.
pub(crate) fn meets_difficulty(hash: [u8; 32], difficulty: u128) -> bool {
    (BigUint::from_bytes_le(&hash) * difficulty).bits() <= 256
}

#[cfg(test)]
mod tests {
    use super::meets_difficulty;
    use num_bigint::BigUint;

    /// Independent oracle retained unchanged from the previous production implementation.
    fn previous_limb_implementation(hash: [u8; 32], difficulty: u128) -> bool {
        // Thirty-two-bit limbs keep every inner accumulation below 2^64:
        // (2^32-1)^2 + (2^32-1) + (2^32-1) < 2^64. This avoids both
        // truncation and the subtle u128 overflow possible when accumulating
        // several 64-by-64-bit partial products in one u128.
        let mut value = [0u32; 8];
        for (index, limb) in value.iter_mut().enumerate() {
            *limb = u32::from_le_bytes(hash[index * 4..(index + 1) * 4].try_into().unwrap());
        }
        let factor = [
            difficulty as u32,
            (difficulty >> 32) as u32,
            (difficulty >> 64) as u32,
            (difficulty >> 96) as u32,
        ];
        let mut product = [0u32; 12];

        for (i, value_limb) in value.into_iter().enumerate() {
            let mut carry = 0u64;
            for (j, factor_limb) in factor.into_iter().enumerate() {
                let accumulated = u64::from(value_limb) * u64::from(factor_limb)
                    + u64::from(product[i + j])
                    + carry;
                product[i + j] = accumulated as u32;
                carry = accumulated >> 32;
            }
            product[i + 4] = carry as u32;
        }

        product[8..].iter().all(|limb| *limb == 0)
    }

    fn to_hash(value: &BigUint) -> [u8; 32] {
        let encoded = value.to_bytes_le();
        let mut result = [0u8; 32];
        result[..encoded.len()].copy_from_slice(&encoded);
        result
    }

    #[test]
    fn accepts_exact_boundary_and_rejects_one_past() {
        let maximum = (BigUint::from(1u8) << 256usize) - BigUint::from(1u8);
        for difficulty in [
            1,
            2,
            17,
            u64::MAX as u128,
            1u128 << 64,
            (1u128 << 64) + 1,
            u128::MAX,
        ] {
            let quotient = &maximum / BigUint::from(difficulty);
            let at_boundary = to_hash(&quotient);
            assert!(meets_difficulty(at_boundary, difficulty));
            assert_eq!(
                meets_difficulty(at_boundary, difficulty),
                previous_limb_implementation(at_boundary, difficulty)
            );
            if difficulty > 1 {
                let one_past = to_hash(&(quotient + BigUint::from(1u8)));
                assert!(!meets_difficulty(one_past, difficulty));
                assert_eq!(
                    meets_difficulty(one_past, difficulty),
                    previous_limb_implementation(one_past, difficulty)
                );
            }
        }
    }

    #[test]
    fn zero_hash_meets_every_positive_difficulty() {
        assert!(meets_difficulty([0; 32], 1));
        assert!(meets_difficulty([0; 32], u128::MAX));
        assert!(previous_limb_implementation([0; 32], 1));
        assert!(previous_limb_implementation([0; 32], u128::MAX));
    }

    #[test]
    fn biguint_implementation_matches_previous_limb_implementation() {
        let mut state = 0x243f_6a88_85a3_08d3u64;
        for _ in 0..10_000 {
            let mut hash = [0u8; 32];
            for chunk in hash.chunks_exact_mut(8) {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                chunk.copy_from_slice(&state.to_le_bytes());
            }
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let low = state as u128;
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            let difficulty = ((state as u128) << 64 | low).max(1);
            assert_eq!(
                meets_difficulty(hash, difficulty),
                previous_limb_implementation(hash, difficulty),
                "hash={} difficulty={difficulty}",
                hex::encode(hash)
            );
        }
    }
}
