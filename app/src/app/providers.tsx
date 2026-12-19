'use client';

import { SelectedWalletAccountContextProvider } from '@solana/react';
import type { UiWallet } from '@wallet-standard/react';
import type { ReactNode } from 'react';
import { ToastProvider } from '@/components/Toast';

const KEY = 'tidelock:selected-wallet';

const stateSync = {
  getSelectedWallet: () => (typeof window === 'undefined' ? null : localStorage.getItem(KEY)),
  storeSelectedWallet: (key: string) => localStorage.setItem(KEY, key),
  deleteSelectedWallet: () => localStorage.removeItem(KEY),
};

const filterWallets = (w: UiWallet) =>
  w.chains.some((c) => c.startsWith('solana:')) && w.features.includes('solana:signAndSendTransaction');

export function Providers({ children }: { children: ReactNode }) {
  return (
    <SelectedWalletAccountContextProvider filterWallets={filterWallets} stateSync={stateSync}>
      <ToastProvider>{children}</ToastProvider>
    </SelectedWalletAccountContextProvider>
  );
}
