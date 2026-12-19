/**
 * Merkle trees for `tidelock_airdrop`, byte-for-byte the same as
 * `programs/tidelock_airdrop/src/merkle.rs`:
 * - leaf = sha256(0x00 ‖ index u64 LE ‖ claimant ‖ amount u64 LE)
 * - node = sha256(0x01 ‖ min(a, b) ‖ max(a, b)); an odd node pairs with itself.
 */
import { sha256 } from '@noble/hashes/sha2.js';
import { getAddressEncoder, getU64Encoder, type Address } from '@solana/kit';

export type Hash = Uint8Array;

export interface AirdropEntry {
  claimant: Address;
  amount: bigint;
}

const concat = (...parts: ArrayLike<number>[]) => {
  const out = new Uint8Array(parts.reduce((n, p) => n + p.length, 0));
  let o = 0;
  for (const p of parts) {
    out.set(p, o);
    o += p.length;
  }
  return out;
};

export function compareBytes(a: Uint8Array, b: Uint8Array): number {
  for (let i = 0; i < Math.min(a.length, b.length); i++) {
    if (a[i] !== b[i]) return a[i]! - b[i]!;
  }
  return a.length - b.length;
}

export function hashLeaf(index: bigint | number, claimant: Address, amount: bigint): Hash {
  const u64 = getU64Encoder();
  return sha256(concat([0], u64.encode(BigInt(index)), getAddressEncoder().encode(claimant), u64.encode(amount)));
}

export function hashNode(a: Hash, b: Hash): Hash {
  const [lo, hi] = compareBytes(a, b) <= 0 ? [a, b] : [b, a];
  return sha256(concat([1], lo, hi));
}

export class MerkleTree {
  readonly levels: Hash[][];

  constructor(readonly entries: AirdropEntry[]) {
    if (entries.length === 0) throw new Error('empty airdrop');
    let level = entries.map((e, i) => hashLeaf(i, e.claimant, e.amount));
    this.levels = [level];
    while (level.length > 1) {
      const next: Hash[] = [];
      for (let i = 0; i < level.length; i += 2) next.push(hashNode(level[i]!, level[i + 1] ?? level[i]!));
      this.levels.push(next);
      level = next;
    }
  }

  get root(): Hash {
    return this.levels[this.levels.length - 1]![0]!;
  }

  get total(): bigint {
    return this.entries.reduce((s, e) => s + e.amount, 0n);
  }

  proof(index: number): Hash[] {
    if (index < 0 || index >= this.entries.length) throw new RangeError(`index ${index} out of range`);
    const out: Hash[] = [];
    let i = index;
    for (const level of this.levels.slice(0, -1)) {
      out.push(level[i ^ 1] ?? level[i]!);
      i = Math.floor(i / 2);
    }
    return out;
  }

  /** Index of a claimant's first entry, or -1. */
  indexOf(claimant: Address): number {
    return this.entries.findIndex((e) => e.claimant === claimant);
  }
}

export function verifyProof(proof: Hash[], root: Hash, leaf: Hash): boolean {
  const acc = proof.reduce((h, p) => hashNode(h, p), leaf);
  return compareBytes(acc, root) === 0;
}

/** Schedule id a vesting airdrop claim uses: first 8 bytes (LE) of sha256(distributor ‖ index). */
export function airdropScheduleId(distributor: Address, index: bigint | number): bigint {
  const h = sha256(concat(getAddressEncoder().encode(distributor), getU64Encoder().encode(BigInt(index))));
  let id = 0n;
  for (let i = 7; i >= 0; i--) id = (id << 8n) | BigInt(h[i]!);
  return id;
}

export const toHex = (h: Uint8Array) => Array.from(h, (b) => b.toString(16).padStart(2, '0')).join('');
