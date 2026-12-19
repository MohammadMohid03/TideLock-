/**
 * CSV import for airdrop and vesting batches. Accepts `wallet,amount` with
 * an optional header; amounts are decimal token units converted with the
 * mint's decimals (no floating point).
 */
import { isAddress, type Address } from '@solana/kit';
import type { AirdropEntry } from './merkle.js';

export interface CsvError {
  line: number;
  message: string;
}

export interface CsvResult {
  entries: AirdropEntry[];
  errors: CsvError[];
  total: bigint;
}

/** "12.5" with 6 decimals → 12_500_000n. Rejects more decimals than the mint has. */
export function parseAmount(text: string, decimals: number): bigint {
  const t = text.trim().replace(/_/g, '');
  const m = /^(\d+)(?:\.(\d+))?$/.exec(t);
  if (!m) throw new Error(`invalid amount "${text}"`);
  const frac = m[2] ?? '';
  if (frac.length > decimals) throw new Error(`"${text}" has more than ${decimals} decimals`);
  return BigInt(m[1]!) * 10n ** BigInt(decimals) + BigInt(frac.padEnd(decimals, '0') || '0');
}

export function formatAmount(amount: bigint, decimals: number): string {
  const base = 10n ** BigInt(decimals);
  const whole = amount / base;
  const frac = (amount % base).toString().padStart(decimals, '0').replace(/0+$/, '');
  return frac ? `${whole.toLocaleString('en-US')}.${frac}` : whole.toLocaleString('en-US');
}

export function parseAirdropCsv(text: string, decimals: number, opts: { mergeDuplicates?: boolean } = {}): CsvResult {
  const entries: AirdropEntry[] = [];
  const errors: CsvError[] = [];
  const seen = new Map<string, number>();
  const lines = text.split(/\r?\n/);
  lines.forEach((raw, i) => {
    const line = raw.trim();
    if (!line || line.startsWith('#')) return;
    const [wallet = '', amount = '', ...rest] = line.split(/[,;\t]/).map((s) => s.trim());
    if (i === 0 && !isAddress(wallet) && /wallet|address|recipient/i.test(wallet)) return;
    if (rest.some((r) => r !== '')) {
      errors.push({ line: i + 1, message: 'expected two columns: wallet,amount' });
      return;
    }
    if (!isAddress(wallet)) {
      errors.push({ line: i + 1, message: `invalid wallet "${wallet}"` });
      return;
    }
    let value: bigint;
    try {
      value = parseAmount(amount, decimals);
    } catch (e) {
      errors.push({ line: i + 1, message: (e as Error).message });
      return;
    }
    if (value === 0n) {
      errors.push({ line: i + 1, message: 'amount must be positive' });
      return;
    }
    const prev = seen.get(wallet);
    if (prev !== undefined) {
      if (opts.mergeDuplicates) {
        entries[prev] = { claimant: wallet as Address, amount: entries[prev]!.amount + value };
        return;
      }
      errors.push({ line: i + 1, message: `duplicate wallet ${wallet}` });
      return;
    }
    seen.set(wallet, entries.length);
    entries.push({ claimant: wallet as Address, amount: value });
  });
  return { entries, errors, total: entries.reduce((s, e) => s + e.amount, 0n) };
}
