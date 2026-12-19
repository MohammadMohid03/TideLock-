//! Merkle proofs over sha256 with domain separation.
//!
//! - leaf = sha256(0x00 ‖ index (u64 LE) ‖ claimant ‖ amount (u64 LE))
//! - node = sha256(0x01 ‖ min(a, b) ‖ max(a, b))
//!
//! The prefixes stop a 64-byte internal node from being passed off as a
//! leaf (second-preimage attack). Sorting each pair means proofs need no
//! left/right flags; the SDK builds trees the same way.

use anchor_lang::prelude::Pubkey;
use solana_sha256_hasher::hashv;

pub const LEAF_PREFIX: &[u8] = &[0];
pub const NODE_PREFIX: &[u8] = &[1];
/// Deepest proof accepted (2^24 ≈ 16.7 M leaves).
pub const MAX_PROOF_LEN: usize = 24;

pub fn leaf(index: u64, claimant: &Pubkey, amount: u64) -> [u8; 32] {
    hashv(&[
        LEAF_PREFIX,
        &index.to_le_bytes(),
        claimant.as_ref(),
        &amount.to_le_bytes(),
    ])
    .to_bytes()
}

pub fn node(a: &[u8; 32], b: &[u8; 32]) -> [u8; 32] {
    let (lo, hi) = if a <= b { (a, b) } else { (b, a) };
    hashv(&[NODE_PREFIX, lo, hi]).to_bytes()
}

pub fn verify(proof: &[[u8; 32]], root: &[u8; 32], leaf: [u8; 32]) -> bool {
    proof.len() <= MAX_PROOF_LEN && proof.iter().fold(leaf, |acc, p| node(&acc, p)) == *root
}

/// Builds every level of a tree (level 0 = leaves); an odd node is paired
/// with itself. Used by tests and tooling, not on chain.
pub fn build_levels(leaves: Vec<[u8; 32]>) -> Vec<Vec<[u8; 32]>> {
    let mut levels = vec![leaves];
    while levels.last().is_some_and(|l| l.len() > 1) {
        let prev = levels.last().map_or(&[][..], |l| l.as_slice());
        let next: Vec<[u8; 32]> = prev
            .chunks(2)
            .map(|c| node(&c[0], c.get(1).unwrap_or(&c[0])))
            .collect();
        levels.push(next);
    }
    levels
}

/// Proof for leaf `index` from `build_levels` output.
pub fn proof(levels: &[Vec<[u8; 32]>], mut index: usize) -> Vec<[u8; 32]> {
    let mut out = Vec::new();
    for level in &levels[..levels.len().saturating_sub(1)] {
        let sibling = index ^ 1;
        out.push(*level.get(sibling).unwrap_or(&level[index]));
        index /= 2;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proofs_verify_and_tampering_fails() {
        let users: Vec<Pubkey> = (0..13).map(|_| Pubkey::new_unique()).collect();
        let leaves: Vec<[u8; 32]> = users
            .iter()
            .enumerate()
            .map(|(i, u)| leaf(i as u64, u, 100 + i as u64))
            .collect();
        let levels = build_levels(leaves.clone());
        let root = levels.last().unwrap()[0];
        for (i, l) in leaves.iter().enumerate() {
            let p = proof(&levels, i);
            assert!(verify(&p, &root, *l));
            assert!(!verify(&p, &root, leaf(i as u64, &users[i], 1)));
        }
        // Over-long proofs are refused.
        assert!(!verify(&[[0u8; 32]; MAX_PROOF_LEN + 1], &root, leaves[0]));
        // Single-leaf tree: root is the leaf, empty proof.
        let one = build_levels(vec![leaves[0]]);
        assert!(verify(&[], &one[0][0], leaves[0]));
    }

    /// Fixed vector shared with the TypeScript SDK (sdk/test/merkle.test.ts).
    #[test]
    fn cross_language_vector() {
        let users: Vec<Pubkey> = (1u8..=5).map(|b| Pubkey::new_from_array([b; 32])).collect();
        let leaves: Vec<[u8; 32]> = users
            .iter()
            .enumerate()
            .map(|(i, u)| leaf(i as u64, u, 1_000 * (i as u64 + 1)))
            .collect();
        let levels = build_levels(leaves);
        let root = levels.last().unwrap()[0];
        let hex: String = root.iter().map(|b| format!("{b:02x}")).collect();
        println!("root {hex}");
        let id = crate::schedule_id(&Pubkey::new_from_array([9; 32]), 3);
        println!("schedule_id {id}");
        assert_eq!(hex, VECTOR_ROOT);
        assert_eq!(id, VECTOR_SCHEDULE_ID);
    }

    const VECTOR_ROOT: &str = "94725d818fd1ddbf93bdbfd7239b08eccee6957040ac3c1ba6b4ca5e2ae4e1f6";
    const VECTOR_SCHEDULE_ID: u64 = 8_606_089_866_220_732_425;
}
