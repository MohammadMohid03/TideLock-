'use client';

import { useSelectedWalletAccount } from '@solana/react';
import { useConnect, useDisconnect, type UiWallet } from '@wallet-standard/react';
import { useState } from 'react';
import { short } from '@/lib/format';

function WalletOption({ wallet, onDone }: { wallet: UiWallet; onDone: () => void }) {
  const [, setSelected] = useSelectedWalletAccount();
  const [connecting, connect] = useConnect(wallet);
  return (
    <button
      className="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left text-sm hover:bg-deep"
      disabled={connecting}
      onClick={async () => {
        const accounts = await connect();
        if (accounts[0]) setSelected(accounts[0]);
        onDone();
      }}
    >
      {/* eslint-disable-next-line @next/next/no-img-element */}
      <img src={wallet.icon} alt="" className="h-6 w-6 rounded" />
      {wallet.name}
      {connecting && <span className="ml-auto text-xs text-mist">connecting…</span>}
    </button>
  );
}

function Disconnect({ wallet }: { wallet: UiWallet }) {
  const [, setSelected] = useSelectedWalletAccount();
  const [busy, disconnect] = useDisconnect(wallet);
  return (
    <button
      className="w-full rounded-lg px-3 py-2 text-left text-sm text-coral hover:bg-deep"
      disabled={busy}
      onClick={async () => {
        await disconnect();
        setSelected(undefined);
      }}
    >
      Disconnect
    </button>
  );
}

export function WalletButton() {
  const [selected, , wallets] = useSelectedWalletAccount();
  const [open, setOpen] = useState(false);
  const current = selected && wallets.find((w) => w.accounts.some((a) => a.address === selected.address));
  return (
    <div className="relative">
      <button className={selected ? 'btn-ghost font-mono' : 'btn'} onClick={() => setOpen((o) => !o)}>
        {selected ? short(selected.address) : 'Connect wallet'}
      </button>
      {open && (
        <div className="card absolute right-0 z-40 mt-2 w-64 !p-2 shadow-2xl">
          {wallets.length === 0 && (
            <p className="p-3 text-sm text-mist">
              No Solana wallet found. Install Phantom, Solflare or Backpack and switch it to <b>Devnet</b>.
            </p>
          )}
          {wallets.map((w) => (
            <WalletOption key={w.name} wallet={w} onDone={() => setOpen(false)} />
          ))}
          {current && <Disconnect wallet={current} />}
        </div>
      )}
    </div>
  );
}
