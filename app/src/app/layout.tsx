import type { Metadata } from 'next';
import Link from 'next/link';
import type { ReactNode } from 'react';
import './globals.css';
import { Providers } from './providers';
import { WalletButton } from '@/components/WalletButton';
import { NavLinks } from '@/components/NavLinks';
import { CLUSTER } from '@/lib/config';

export const metadata: Metadata = {
  title: 'Tidelock — token launch suite on Solana (devnet)',
  description:
    'Vesting with clawback, staking of locked tokens, OTC sales of vesting positions, Merkle airdrops and DAO voting power. Solana devnet demo.',
};

export default function RootLayout({ children }: { children: ReactNode }) {
  return (
    <html lang="en">
      <body className="font-sans antialiased">
        <Providers>
          <div className="bg-sand/90 py-1 text-center text-xs font-semibold text-ink">
            {CLUSTER.toUpperCase()} ONLY · unaudited demo software · tokens have no value
          </div>
          <header className="mx-auto flex max-w-6xl items-center gap-6 px-5 py-4">
            <Link href="/" className="flex items-center gap-2 text-lg font-bold tracking-tight">
              <Logo /> Tidelock
              <span className="rounded-full border border-tide/50 px-2 py-0.5 text-[10px] font-semibold uppercase text-tide">{CLUSTER}</span>
            </Link>
            <NavLinks />
            <div className="ml-auto">
              <WalletButton />
            </div>
          </header>
          <main className="mx-auto max-w-6xl px-5 pb-24">{children}</main>
          <footer className="mx-auto max-w-6xl px-5 pb-10 text-xs text-mist">
            Open source ·{' '}
            <a className="underline" href="https://github.com/MohammadMohid03/TideLock-">
              github.com/MohammadMohid03/TideLock-
            </a>
          </footer>
        </Providers>
      </body>
    </html>
  );
}

function Logo() {
  return (
    <svg width="26" height="26" viewBox="0 0 32 32" aria-hidden>
      <rect x="7" y="13" width="18" height="14" rx="3" fill="#2dd4bf" />
      <path d="M11 13V9a5 5 0 0 1 10 0v4" stroke="#2dd4bf" strokeWidth="2.5" fill="none" />
      <path d="M8 21c2.5-2 5-2 8 0s5.5 2 8 0" stroke="#06121f" strokeWidth="2" fill="none" />
    </svg>
  );
}
