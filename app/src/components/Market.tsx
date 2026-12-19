'use client';

import { useCallback, useEffect, useState } from 'react';
import { getBase58Decoder, type Address, type TransactionSendingSigner } from '@solana/kit';
import { findStakePositionPda, vesting, TIDELOCK_VESTING_PROGRAM_ADDRESS } from '@tidelock/sdk';
import { createAtaIdempotentIx, fetchMint, findAta, nowSecs, rpc, type MintInfo } from '@/lib/solana';
import { termsOf } from '@/lib/schedules';
import { useTx } from '@/lib/useSigner';
import { date, fmt, short } from '@/lib/format';
import { VestingChart } from './VestingChart';

type Row = {
  listing: Address;
  l: vesting.Listing;
  s: vesting.Schedule;
  quote: MintInfo;
  base: MintInfo;
};

async function loadListings(): Promise<Row[]> {
  const res = await rpc
    .getProgramAccounts(TIDELOCK_VESTING_PROGRAM_ADDRESS, {
      encoding: 'base64',
      filters: [{ memcmp: { offset: 0n, bytes: getBase58Decoder().decode(vesting.getListingDiscriminatorBytes()) as never, encoding: 'base58' } }],
    })
    .send();
  const dec = vesting.getListingDecoder();
  const now = nowSecs();
  const rows = await Promise.all(
    res.map(async (r) => {
      const l = dec.decode(Uint8Array.from(atob(r.account.data[0] as string), (c) => c.charCodeAt(0)));
      if (l.expiryTs <= now) return null;
      const s = (await vesting.fetchSchedule(rpc, l.schedule)).data;
      const project = (await vesting.fetchProject(rpc, s.project)).data;
      return { listing: r.pubkey, l, s, quote: await fetchMint(l.quoteMint), base: await fetchMint(project.mint) };
    }),
  );
  return rows.filter((r): r is Row => r !== null);
}

/** Open OTC listings of vesting positions. */
export function Market({ signer, me, onChange }: { signer: TransactionSendingSigner; me: Address; onChange: () => void }) {
  const { busy, run } = useTx(signer);
  const [rows, setRows] = useState<Row[] | null>(null);
  const reload = useCallback(() => {
    loadListings().then(setRows).catch(() => setRows([]));
  }, []);
  useEffect(reload, [reload]);

  const buy = (r: Row) =>
    run('Buy position', async () => {
      const buyerQuote = await findAta(signer.address, r.quote.address, r.quote.tokenProgram);
      const sellerQuote = await findAta(r.l.seller, r.quote.address, r.quote.tokenProgram);
      const [stakePosition] = await findStakePositionPda(r.l.schedule);
      return [
        createAtaIdempotentIx(signer, sellerQuote, r.l.seller, r.quote.address, r.quote.tokenProgram),
        vesting.getBuyInstruction({
          buyer: signer,
          schedule: r.l.schedule,
          listing: r.listing,
          seller: r.l.seller,
          quoteMint: r.quote.address,
          buyerQuote,
          sellerQuote,
          stakePosition,
          quoteTokenProgram: r.quote.tokenProgram,
          expectedPrice: r.l.price,
        }),
      ];
    }).then(() => {
      reload();
      onChange();
    });

  return (
    <section className="space-y-3">
      <div className="flex items-end justify-between">
        <div>
          <h2 className="text-xl font-semibold">OTC market</h2>
          <p className="text-sm text-mist">Buy someone&apos;s vesting position. You receive the schedule as-is: same unlock dates, same clawback rules.</p>
        </div>
        <button className="btn-ghost" onClick={reload}>
          Refresh
        </button>
      </div>
      {rows === null && <div className="card animate-pulse text-mist">Loading listings…</div>}
      {rows?.length === 0 && <div className="card text-sm text-mist">No open listings.</div>}
      <div className="grid gap-4 md:grid-cols-2">
        {rows?.map((r) => {
          const remaining = r.s.total - r.s.clawedBack - r.s.released;
          return (
            <div key={r.listing} className="card space-y-3">
              <div className="flex justify-between text-sm">
                <span>
                  <b className="font-mono">{fmt(remaining, r.base.decimals)}</b> <span className="text-mist">tokens left · seller {short(r.l.seller)}</span>
                </span>
                {r.s.revocable && <span className="text-xs text-sand">revocable</span>}
              </div>
              <VestingChart terms={termsOf(r.s)} now={nowSecs()} released={r.s.released} height={90} />
              <div className="flex items-center justify-between">
                <div>
                  <div className="font-mono text-lg text-tide">{fmt(r.l.price, r.quote.decimals)}</div>
                  <div className="text-xs text-mist">
                    quote {short(r.quote.address)} · until {date(r.l.expiryTs)}
                  </div>
                </div>
                <button className="btn" disabled={busy || r.l.seller === me} onClick={() => buy(r)}>
                  {r.l.seller === me ? 'Your listing' : 'Buy'}
                </button>
              </div>
            </div>
          );
        })}
      </div>
    </section>
  );
}
