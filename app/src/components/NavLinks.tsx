'use client';

import Link from 'next/link';
import { usePathname } from 'next/navigation';

const LINKS = [
  ['/investor', 'My vesting'],
  ['/admin', 'Launch console'],
  ['/airdrop', 'Airdrops'],
  ['/faucet', 'Demo faucet'],
] as const;

export function NavLinks() {
  const path = usePathname();
  return (
    <nav className="hidden gap-1 md:flex">
      {LINKS.map(([href, label]) => (
        <Link
          key={href}
          href={href}
          className={`rounded-lg px-3 py-1.5 text-sm ${path.startsWith(href) ? 'bg-panel text-foam' : 'text-mist hover:text-foam'}`}
        >
          {label}
        </Link>
      ))}
    </nav>
  );
}
