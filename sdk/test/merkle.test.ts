import { describe, expect, it } from 'vitest';
import { getAddressDecoder, type Address } from '@solana/kit';
import { MerkleTree, airdropScheduleId, hashLeaf, toHex, verifyProof } from '../src/merkle.js';

const key = (b: number) => getAddressDecoder().decode(new Uint8Array(32).fill(b)) as Address;

describe('merkle', () => {
  it('matches the on-chain Rust implementation (shared vector)', () => {
    const entries = [1, 2, 3, 4, 5].map((b, i) => ({ claimant: key(b), amount: 1000n * BigInt(i + 1) }));
    const tree = new MerkleTree(entries);
    // Same vector as programs/tidelock_airdrop/src/merkle.rs::cross_language_vector.
    expect(toHex(tree.root)).toBe('94725d818fd1ddbf93bdbfd7239b08eccee6957040ac3c1ba6b4ca5e2ae4e1f6');
    expect(airdropScheduleId(key(9), 3)).toBe(8_606_089_866_220_732_425n);
  });

  it('proves every leaf and rejects tampering', () => {
    const entries = Array.from({ length: 37 }, (_, i) => ({ claimant: key(i + 1), amount: BigInt(i + 1) }));
    const tree = new MerkleTree(entries);
    expect(tree.total).toBe(703n);
    entries.forEach((e, i) => {
      const proof = tree.proof(i);
      expect(proof.length).toBe(6);
      expect(verifyProof(proof, tree.root, hashLeaf(i, e.claimant, e.amount))).toBe(true);
      expect(verifyProof(proof, tree.root, hashLeaf(i, e.claimant, e.amount + 1n))).toBe(false);
      expect(verifyProof(proof, tree.root, hashLeaf(i + 1, e.claimant, e.amount))).toBe(false);
    });
    expect(() => tree.proof(37)).toThrow(RangeError);
    expect(tree.indexOf(key(5))).toBe(4);
  });

  it('handles a single-entry tree', () => {
    const tree = new MerkleTree([{ claimant: key(1), amount: 5n }]);
    expect(tree.proof(0)).toEqual([]);
    expect(verifyProof([], tree.root, hashLeaf(0, key(1), 5n))).toBe(true);
  });
});
