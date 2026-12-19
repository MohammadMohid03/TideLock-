import { address, type Address } from '@solana/kit';

export const RPC_URL = process.env.NEXT_PUBLIC_RPC_URL ?? 'https://api.devnet.solana.com';
export const CLUSTER = (process.env.NEXT_PUBLIC_CLUSTER ?? 'devnet') as 'devnet' | 'localnet';
export const CHAIN = CLUSTER === 'localnet' ? 'solana:localnet' : 'solana:devnet';
export const DEMO_MINT: Address | null = process.env.NEXT_PUBLIC_DEMO_MINT
  ? address(process.env.NEXT_PUBLIC_DEMO_MINT)
  : null;

if (/mainnet/i.test(RPC_URL)) {
  throw new Error('Tidelock is devnet-only: refusing to start against a mainnet RPC.');
}

export const explorer = (kind: 'address' | 'tx', value: string) =>
  `https://explorer.solana.com/${kind}/${value}?cluster=${CLUSTER === 'localnet' ? 'custom&customUrl=' + encodeURIComponent(RPC_URL) : 'devnet'}`;
