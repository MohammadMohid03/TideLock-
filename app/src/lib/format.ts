import { formatAmount } from '@tidelock/sdk';

export const short = (a: string, n = 4) => `${a.slice(0, n)}…${a.slice(-n)}`;
export const fmt = (amount: bigint, decimals: number) => formatAmount(amount, decimals);
export const date = (ts: bigint) =>
  new Date(Number(ts) * 1000).toLocaleString('en-US', { dateStyle: 'medium', timeStyle: 'short' });
export const dateShort = (ts: bigint) => new Date(Number(ts) * 1000).toLocaleDateString('en-US', { month: 'short', day: 'numeric', year: '2-digit' });
export const toUnix = (local: string) => BigInt(Math.floor(new Date(local).getTime() / 1000));
export const toLocalInput = (ts: bigint) => {
  const d = new Date(Number(ts) * 1000);
  const off = d.getTimezoneOffset() * 60_000;
  return new Date(d.getTime() - off).toISOString().slice(0, 16);
};
