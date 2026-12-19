'use client';

import { useSelectedWalletAccount, useWalletAccountTransactionSendingSigner } from '@solana/react';
import type { UiWalletAccount } from '@wallet-standard/react';
import { useCallback, useState } from 'react';
import type { Instruction, TransactionSendingSigner } from '@solana/kit';
import { CHAIN } from './config';
import { errorMessage, sendIxs } from './solana';
import { useToast } from '@/components/Toast';

/** Signer for the selected account. Must be rendered only when an account is selected. */
export function useSigner(account: UiWalletAccount): TransactionSendingSigner {
  return useWalletAccountTransactionSendingSigner(account, CHAIN);
}

export function useAccount() {
  const [account] = useSelectedWalletAccount();
  return account;
}

/** Runs a transaction with toasts and a busy flag. */
export function useTx(signer: TransactionSendingSigner) {
  const toast = useToast();
  const [busy, setBusy] = useState(false);
  const run = useCallback(
    async (label: string, build: () => Promise<Instruction[]>): Promise<string | null> => {
      setBusy(true);
      try {
        const ixs = await build();
        const sig = await sendIxs(signer, ixs);
        toast({ kind: 'ok', text: `${label}: confirmed`, sig });
        return sig;
      } catch (e) {
        console.error(e);
        toast({ kind: 'err', text: `${label} failed — ${errorMessage(e)}` });
        return null;
      } finally {
        setBusy(false);
      }
    },
    [signer, toast],
  );
  return { busy, run };
}
