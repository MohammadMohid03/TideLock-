'use client';

import { useCallback, useEffect, useState } from 'react';
import type { Address, TransactionSendingSigner } from '@solana/kit';
import type { UiWalletAccount } from '@wallet-standard/react';
import {
  claimable,
  findListingPda,
  findStakePositionPda,
  vesting,
  TIDELOCK_VESTING_PROGRAM_ADDRESS,
} from '@tidelock/sdk';
import { VestingChart } from '@/components/VestingChart';
import { ConnectPrompt } from '@/components/ConnectPrompt';
import { schedulesOfBeneficiary, termsOf, type ScheduleAccount } from '@/lib/schedules';
import { createAtaIdempotentIx, fetchMint, findAta, nowSecs, rpc, type MintInfo } from '@/lib/solana';
import { useAccount, useSigner, useTx } from '@/lib/useSigner';
import { date, fmt, short, toUnix } from '@/lib/format';
import { explorer } from '@/lib/config';
import { Market } from '@/components/Market';

export default function InvestorPage() {
  const account = useAccount();
  return (
    <div className="space-y-8">
      <section className="pt-6">
        <h1 className="text-3xl font-bold">My vesting</h1>
        <p className="mt-1 text-mist">Every schedule paying out to your wallet, what is unlocked right now, and what you can do with the rest.</p>
      </section>
      {account ? <Investor account={account} /> : <ConnectPrompt what="see your vesting schedules" />}
    </div>
  );
}

function Investor({ account }: { account: UiWalletAccount }) {
  const signer = useSigner(account);
  const [rows, setRows] = useState<ScheduleAccount[] | null>(null);
  const [mints, setMints] = useState<Record<string, MintInfo & { project: vesting.Project }>>({});
  const [error, setError] = useState<string | null>(null);
  const [now, setNow] = useState(nowSecs());

  const load = useCallback(async () => {
    setError(null);
    try {
      const list = await schedulesOfBeneficiary(account.address as Address);
      list.sort((a, b) => Number(a.data.endTs - b.data.endTs));
      const projects = [...new Set(list.map((s) => s.data.project))];
      const info: typeof mints = {};
      await Promise.all(
        projects.map(async (p) => {
          const project = await vesting.fetchProject(rpc, p);
          info[p] = { ...(await fetchMint(project.data.mint)), project: project.data };
        }),
      );
      setMints(info);
      setRows(list);
    } catch (e) {
      setError((e as Error).message);
      setRows([]);
    }
  }, [account.address]);

  useEffect(() => {
    void load();
    const t = setInterval(() => setNow(nowSecs()), 15_000);
    return () => clearInterval(t);
  }, [load]);

  if (rows === null) return <div className="card animate-pulse text-mist">Loading schedules from {short(TIDELOCK_VESTING_PROGRAM_ADDRESS)}…</div>;

  return (
    <div className="space-y-6">
      {error && <div className="card !border-coral/60 text-sm text-coral">{error}</div>}
      {rows.length === 0 && (
        <div className="card text-mist">
          No schedules for <span className="font-mono">{short(account.address)}</span> yet. Ask a project admin to create one, or claim a vesting airdrop.
        </div>
      )}
      <div className="grid gap-5 lg:grid-cols-2">
        {rows.map((s) => {
          const m = mints[s.data.project];
          return m ? <ScheduleCard key={s.address} s={s} mint={m} now={now} signer={signer} onChange={load} /> : null;
        })}
      </div>
      <Market signer={signer} me={account.address as Address} onChange={load} />
    </div>
  );
}

function ScheduleCard({
  s,
  mint,
  now,
  signer,
  onChange,
}: {
  s: ScheduleAccount;
  mint: MintInfo & { project: vesting.Project };
  now: bigint;
  signer: TransactionSendingSigner;
  onChange: () => void;
}) {
  const { busy, run } = useTx(signer);
  const d = s.data;
  const terms = termsOf(d);
  const revokedAt = d.revokedAt > 0n ? d.revokedAt : undefined;
  const total = d.total - d.clawedBack;
  const canClaim = d.listed ? 0n : claimable(terms, d.released, now, revokedAt, d.staked);
  const locked = total - d.released - canClaim;
  const [price, setPrice] = useState('');
  const [quote, setQuote] = useState('');
  const [expiry, setExpiry] = useState('');

  const claim = () =>
    run('Claim', async () => {
      const dest = await findAta(signer.address, mint.address, mint.tokenProgram);
      return [
        createAtaIdempotentIx(signer, dest, signer.address, mint.address, mint.tokenProgram),
        vesting.getClaimInstruction({
          beneficiary: signer,
          project: d.project,
          schedule: s.address,
          mint: mint.address,
          vault: mint.project.vault,
          destination: dest,
          tokenProgram: mint.tokenProgram,
        }),
      ];
    }).then(onChange);

  const list = () =>
    run('List for sale', async () => {
      const q = await fetchMint(quote as Address);
      const units = BigInt(Math.round(Number(price) * 10 ** q.decimals));
      return [
        await vesting.getListInstructionAsync({
          beneficiary: signer,
          schedule: s.address,
          quoteMint: q.address,
          price: units,
          expiryTs: toUnix(expiry),
        }),
      ];
    }).then(onChange);

  const cancel = () =>
    run('Cancel listing', async () => {
      const [listing] = await findListingPda(s.address);
      return [vesting.getCancelListingInstruction({ seller: signer, schedule: s.address, listing })];
    }).then(onChange);

  return (
    <article className="card space-y-4">
      <header className="flex items-start justify-between gap-3">
        <div>
          <div className="text-xs uppercase tracking-wide text-mist">
            {terms.kind === 'linear' ? 'Linear' : `${terms.milestones.length} milestones`} · #{d.id.toString()}
          </div>
          <a className="font-mono text-sm hover:text-tide" href={explorer('address', s.address)} target="_blank" rel="noreferrer">
            {short(s.address, 6)} ↗
          </a>
        </div>
        <div className="flex flex-wrap justify-end gap-1 text-[11px]">
          {d.revocable && <Badge tone="sand">revocable</Badge>}
          {revokedAt && <Badge tone="coral">revoked {date(revokedAt)}</Badge>}
          {d.staked > 0n && <Badge tone="tide">{fmt(d.staked, mint.decimals)} staked</Badge>}
          {d.listed && <Badge tone="sand">listed for sale</Badge>}
        </div>
      </header>
      <VestingChart terms={terms} now={now} released={d.released} />
      <dl className="grid grid-cols-3 gap-3 text-sm">
        <Stat label="Claimable now" value={fmt(canClaim, mint.decimals)} accent />
        <Stat label="Still locked" value={fmt(locked > 0n ? locked : 0n, mint.decimals)} />
        <Stat label="Released" value={`${fmt(d.released, mint.decimals)} / ${fmt(total, mint.decimals)}`} />
      </dl>
      <div className="flex flex-wrap gap-2">
        <button className="btn" disabled={busy || canClaim === 0n} onClick={claim}>
          Claim {canClaim > 0n ? fmt(canClaim, mint.decimals) : ''}
        </button>
        {d.listed && (
          <button className="btn-ghost" disabled={busy} onClick={cancel}>
            Cancel listing
          </button>
        )}
      </div>
      {!d.listed && !revokedAt && d.staked === 0n && d.released < total && (
        <details className="rounded-lg border border-line p-3 text-sm">
          <summary className="cursor-pointer text-mist">Sell this position (OTC)</summary>
          <p className="mt-2 text-xs text-mist">
            The buyer pays you in the quote token and becomes the beneficiary. Terms, cliff and clawback rules stay exactly as they are.
          </p>
          <div className="mt-3 grid gap-2 sm:grid-cols-3">
            <input className="field" placeholder="Quote mint (e.g. devnet USDC)" value={quote} onChange={(e) => setQuote(e.target.value.trim())} />
            <input className="field" placeholder="Price" inputMode="decimal" value={price} onChange={(e) => setPrice(e.target.value)} />
            <input className="field" type="datetime-local" value={expiry} onChange={(e) => setExpiry(e.target.value)} />
          </div>
          <button className="btn mt-3" disabled={busy || !price || !quote || !expiry} onClick={list}>
            List position
          </button>
        </details>
      )}
      <StakeBox s={s} mint={mint} signer={signer} onChange={onChange} />
    </article>
  );
}

function StakeBox({
  s,
  mint,
  signer,
  onChange,
}: {
  s: ScheduleAccount;
  mint: MintInfo & { project: vesting.Project };
  signer: TransactionSendingSigner;
  onChange: () => void;
}) {
  const { busy, run } = useTx(signer);
  const [pool, setPool] = useState<vesting.StakePool | null | undefined>(undefined);
  const [position, setPosition] = useState<vesting.StakePosition | null>(null);
  const [amount, setAmount] = useState('');
  const [days, setDays] = useState('0');
  const d = s.data;

  useEffect(() => {
    (async () => {
      const [poolAddr] = await vesting.findStakePoolPda({ project: d.project });
      const p = await vesting.fetchMaybeStakePool(rpc, poolAddr);
      setPool(p.exists ? p.data : null);
      const [pos] = await findStakePositionPda(s.address);
      const ps = await vesting.fetchMaybeStakePosition(rpc, pos);
      setPosition(ps.exists ? ps.data : null);
    })().catch(() => setPool(null));
  }, [d.project, s.address, d.staked]);

  if (!pool || d.revokedAt > 0n || d.listed) return null;
  const stakeable = d.total - d.clawedBack - d.released - d.staked;

  const stake = () =>
    run('Stake', async () => {
      const units = BigInt(Math.round(Number(amount) * 10 ** mint.decimals));
      return [
        await vesting.getStakeInstructionAsync({
          beneficiary: signer,
          project: d.project,
          schedule: s.address,
          stakePool: (await vesting.findStakePoolPda({ project: d.project }))[0],
          amount: units,
          lockSecs: BigInt(Number(days) * 86_400),
        }),
      ];
    }).then(onChange);

  return (
    <details className="rounded-lg border border-line p-3 text-sm">
      <summary className="cursor-pointer text-mist">
        Stake locked tokens {position && position.amount > 0n ? `· ${fmt(position.amount, mint.decimals)} staked at ${(position.multiplierBps / 10_000).toFixed(2)}×` : ''}
      </summary>
      <p className="mt-2 text-xs text-mist">
        Earn rewards on tokens that are still vesting. Locking longer multiplies your reward weight and DAO voting power (up to{' '}
        {(pool.maxMultiplierBps / 10_000).toFixed(1)}× for {Math.round(Number(pool.maxLockSecs) / 86_400)} days).
      </p>
      <div className="mt-3 grid gap-2 sm:grid-cols-3">
        <input className="field" placeholder={`Amount (max ${fmt(stakeable, mint.decimals)})`} value={amount} onChange={(e) => setAmount(e.target.value)} />
        <input className="field" placeholder="Lock days" value={days} onChange={(e) => setDays(e.target.value)} />
        <button className="btn" disabled={busy || !amount || stakeable <= 0n} onClick={stake}>
          Stake
        </button>
      </div>
    </details>
  );
}

function Stat({ label, value, accent }: { label: string; value: string; accent?: boolean }) {
  return (
    <div>
      <dt className="text-xs text-mist">{label}</dt>
      <dd className={`font-mono text-base ${accent ? 'text-tide' : ''}`}>{value}</dd>
    </div>
  );
}

function Badge({ children, tone }: { children: React.ReactNode; tone: 'sand' | 'coral' | 'tide' }) {
  const c = { sand: 'border-sand/50 text-sand', coral: 'border-coral/50 text-coral', tide: 'border-tide/50 text-tide' }[tone];
  return <span className={`rounded-full border px-2 py-0.5 ${c}`}>{children}</span>;
}
