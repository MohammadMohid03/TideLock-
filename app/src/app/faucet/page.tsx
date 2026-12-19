'use client';

import { useState } from 'react';
import { useAccount } from '@/lib/useSigner';
import { useToast } from '@/components/Toast';
import { ConnectPrompt } from '@/components/ConnectPrompt';
import { DEMO_MINT, explorer } from '@/lib/config';

export default function FaucetPage() {
  const account = useAccount();
  const toast = useToast();
  const [busy, setBusy] = useState(false);

  const drip = async () => {
    if (!account) return;
    setBusy(true);
    try {
      const r = await fetch('/api/faucet', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ wallet: account.address }) });
      const j = (await r.json()) as { error?: string; signature?: string; amount?: string };
      if (!r.ok) throw new Error(j.error ?? r.statusText);
      toast({ kind: 'ok', text: `Sent ${Number(j.amount).toLocaleString()} TIDE demo tokens`, sig: j.signature });
    } catch (e) {
      toast({ kind: 'err', text: (e as Error).message });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="space-y-6">
      <section className="pt-6">
        <h1 className="text-3xl font-bold">Demo faucet</h1>
        <p className="mt-1 text-mist">Everything here runs on Solana devnet. Get free test SOL for fees and the TIDE demo token to try the console.</p>
      </section>
      <div className="grid gap-5 md:grid-cols-2">
        <div className="card space-y-3">
          <h2 className="font-semibold">1 · Devnet SOL</h2>
          <p className="text-sm text-mist">Transaction fees and account rent are paid in SOL. Request devnet SOL from the official faucet, then switch your wallet to Devnet.</p>
          <a className="btn-ghost" href="https://faucet.solana.com" target="_blank" rel="noreferrer">
            faucet.solana.com ↗
          </a>
        </div>
        <div className="card space-y-3">
          <h2 className="font-semibold">2 · TIDE demo token</h2>
          <p className="text-sm text-mist">
            10,000 TIDE per request (once every 10 minutes). Use them to create a project, fund schedules and run an airdrop.
          </p>
          {DEMO_MINT && (
            <p className="text-xs text-mist">
              Mint:{' '}
              <a className="font-mono text-tide" href={explorer('address', DEMO_MINT)} target="_blank" rel="noreferrer">
                {DEMO_MINT}
              </a>
            </p>
          )}
          {account ? (
            <button className="btn" disabled={busy || !DEMO_MINT} onClick={drip}>
              {busy ? 'Sending…' : DEMO_MINT ? 'Send me TIDE' : 'Faucet not configured'}
            </button>
          ) : (
            <ConnectPrompt what="receive demo tokens" />
          )}
        </div>
      </div>
    </div>
  );
}
