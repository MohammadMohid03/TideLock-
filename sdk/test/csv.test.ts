import { describe, expect, it } from 'vitest';
import { formatAmount, parseAirdropCsv, parseAmount } from '../src/csv.js';

const A = '4yyvSsUzx2PTx3Z48nQwW6hqy3kjKarzuPJp4RoVQBt';
const B = '9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL';

describe('csv', () => {
  it('parses amounts exactly', () => {
    expect(parseAmount('12.5', 6)).toBe(12_500_000n);
    expect(parseAmount('1_000', 0)).toBe(1_000n);
    expect(parseAmount('0.000001', 6)).toBe(1n);
    expect(() => parseAmount('0.0000001', 6)).toThrow();
    expect(() => parseAmount('-1', 6)).toThrow();
    expect(() => parseAmount('1e6', 6)).toThrow();
    expect(formatAmount(12_500_000n, 6)).toBe('12.5');
    expect(formatAmount(1_234_000_000n, 6)).toBe('1,234');
  });

  it('parses a file with header, comments and errors', () => {
    const text = `wallet,amount\n${A},10\n# comment\n\n${B},2.25\nnot-a-key,1\n${A},5\n${B},0\n${B},1,extra`;
    const r = parseAirdropCsv(text, 6);
    expect(r.entries).toEqual([
      { claimant: A, amount: 10_000_000n },
      { claimant: B, amount: 2_250_000n },
    ]);
    expect(r.total).toBe(12_250_000n);
    expect(r.errors.map((e) => e.line)).toEqual([6, 7, 8, 9]);
  });

  it('can merge duplicates', () => {
    const r = parseAirdropCsv(`${A},1\n${A},2`, 0, { mergeDuplicates: true });
    expect(r.entries).toEqual([{ claimant: A, amount: 3n }]);
    expect(r.errors).toEqual([]);
  });
});
