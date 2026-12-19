'use client';

import { Suspense, useEffect, useMemo, useState } from 'react';
import { useSearchParams } from 'next/navigation';
import { address, isAddress, type Address, type TransactionSendingSigner } from '@solana/kit';
import type { UiWalletAccount } from '@wallet-standard/react';
import {
  airdrop,
  airdropScheduleId,
  findClaimBitmapPda,
  findDistributorPda,
  findDistributorVaultPda,
  findProjectPda,
  findSchedulePda,
  MerkleTree,
  parseAirdropCsv,
  toHex,
  vesting,
  TIDELOCK_VESTING_PROGRAM_ADDRESS,
  type AirdropEntry,
} from '@tidelock/sdk';
import { ConnectPrompt } from '@/components/ConnectPrompt';
import { createAtaIdempotentIx, fetchMint, findAta, nowSecs, rpc, type MintInfo } from '@/lib/solana';
import { useAccount, useSigner, useTx } from '@/lib/useSigner';
import { date, fmt, short, toLocalInput, toUnix } from '@/lib/format';
import { explorer } from '@/lib/config';

const DEFAULT_PUBKEY = '11111111111111111111111111111111';

/** File format shared between the creator and claimers. */
type AirdropFile = {
  version: 1;
  cluster: string;
  distributor: Address;
  mint: Address;
  root: string;
  entries: { claimant: Address; amount: string }[];
};

export default function AirdropPage() {
  const account = useAccount();
  const [tab, setTab] = useState<'claim' | 'create'>('claim');
  return (
    <div className="space-y-6">
      <section className="pt-6">
        <h1 className="text-3xl font-bold">Airdrops</h1>
        <p className="mt-1 text-mist">
          Merkle airdrops for thousands of wallets at a fraction of a cent each: one bit per claimant on chain. Pay out instantly, or straight into a vesting
          schedule.
        </p>
      </section>
      <div className="flex gap-2">
        <button className={tab === 'claim' ? 'btn' : 'btn-ghost'} onClick={() => setTab('claim')}>
          Claim
        </button>
        <button className={tab === 'create' ? 'btn' : 'btn-ghost'} onClick={() => setTab('create')}>
          Create
        </button>
      </div>
      {!account ? (
        <ConnectPrompt what={tab === 'claim' ? 'claim an airdrop' : 'create an airdrop'} />
      ) : tab === 'claim' ? (
        <Suspense>
          <Claim account={account} />
        </Suspense>
      ) : (
        <Create account={account} />
      )}
    </div>
  );
}

function Create({ account }: { account: UiWalletAccount }) {
  const signer = useSigner(account);
  const { busy, run } = useTx(signer);
  const [mintInput, setMintInput] = useState('');
  const [mint, setMint] = useState<MintInfo | null>(null);
  const [csv, setCsv] = useState('');
  const [id, setId] = useState(String(Math.floor(Date.now() / 1000)));
  const [close, setClose] = useState(toLocalInput(nowSecs() + 30n * 86_400n));
  const [vest, setVest] = useState(false);
  const [cliffDays, setCliffDays] = useState('30');
  const [months, setMonths] = useState('6');
  const [created, setCreated] = useState<AirdropFile | null>(null);

  useEffect(() => {
    setMint(null);
    if (isAddress(mintInput)) fetchMint(mintInput as Address).then(setMint, () => setMint(null));
  }, [mintInput]);

  const parsed = useMemo(() => (mint && csv.trim() ? parseAirdropCsv(csv, mint.decimals) : null), [csv, mint]);
  const tree = useMemo(() => (parsed && parsed.entries.length > 0 && parsed.errors.length === 0 ? new MerkleTree(parsed.entries) : null), [parsed]);

  const submit = () =>
    run('Create airdrop', async () => {
      if (!mint || !tree) throw new Error('missing input');
      const start = nowSecs();
      const [project] = await findProjectPda(mint.address, signer.address);
      if (vest && !(await vesting.fetchMaybeProject(rpc, project)).exists) {
        throw new Error('Create a vesting project for this mint in the Launch console first');
      }
      const [distributor] = await findDistributorPda(signer.address, mint.address, BigInt(id));
      const ix = await airdrop.getCreateDistributorInstructionAsync({
        admin: signer,
        mint: mint.address,
        source: await findAta(signer.address, mint.address, mint.tokenProgram),
        vestingProject: vest ? project : undefined,
        tokenProgram: mint.tokenProgram,
        id: BigInt(id),
        merkleRoot: tree.root,
        maxTotal: tree.total,
        maxClaims: tree.entries.length,
        closeTs: toUnix(close),
        vesting: vest
          ? { startTs: start, cliffTs: start + BigInt(Number(cliffDays)) * 86_400n, endTs: start + BigInt(Number(months) * 30) * 86_400n, periodSecs: 86_400n }
          : null,
      });
      setCreated({
        version: 1,
        cluster: 'devnet',
        distributor,
        mint: mint.address,
        root: toHex(tree.root),
        entries: tree.entries.map((e) => ({ claimant: e.claimant, amount: e.amount.toString() })),
      });
      return [ix];
    });

  const download = () => {
    if (!created) return;
    const blob = new Blob([JSON.stringify(created, null, 2)], { type: 'application/json' });
    const a = document.createElement('a');
    a.href = URL.createObjectURL(blob);
    a.download = `tidelock-airdrop-${short(created.distributor, 6)}.json`;
    a.click();
  };

  return (
    <div className="space-y-4">
      <div className="card space-y-3">
        <div className="grid gap-3 md:grid-cols-3">
          <div className="md:col-span-2">
            <label className="label">Token mint</label>
            <input className="field font-mono" value={mintInput} onChange={(e) => setMintInput(e.target.value.trim())} />
          </div>
          <div>
            <label className="label">Airdrop id</label>
            <input className="field font-mono" value={id} onChange={(e) => setId(e.target.value.replace(/\D/g, ''))} />
          </div>
        </div>
        <label className="label">Recipients CSV (wallet,amount)</label>
        <textarea className="field h-36 font-mono text-xs" value={csv} onChange={(e) => setCsv(e.target.value)} />
        <div className="grid gap-3 md:grid-cols-3">
          <div>
            <label className="label">Unclaimed tokens return after</label>
            <input className="field" type="datetime-local" value={close} onChange={(e) => setClose(e.target.value)} />
          </div>
          <label className="flex items-center gap-2 self-end pb-2 text-sm">
            <input type="checkbox" checked={vest} onChange={(e) => setVest(e.target.checked)} /> Claims vest (needs a vesting project)
          </label>
          {vest && (
            <div className="grid grid-cols-2 gap-2">
              <div>
                <label className="label">Cliff days</label>
                <input className="field" value={cliffDays} onChange={(e) => setCliffDays(e.target.value)} />
              </div>
              <div>
                <label className="label">Months</label>
                <input className="field" value={months} onChange={(e) => setMonths(e.target.value)} />
              </div>
            </div>
          )}
        </div>
        {parsed?.errors.slice(0, 5).map((e) => (
          <p key={e.line} className="text-xs text-coral">
            line {e.line}: {e.message}
          </p>
        ))}
        {tree && mint && (
          <dl className="grid grid-cols-2 gap-3 rounded-lg bg-deep p-3 text-xs md:grid-cols-4">
            <div>
              <dt className="text-mist">Recipients</dt>
              <dd className="font-mono">{tree.entries.length.toLocaleString()}</dd>
            </div>
            <div>
              <dt className="text-mist">Total</dt>
              <dd className="font-mono">{fmt(tree.total, mint.decimals)}</dd>
            </div>
            <div>
              <dt className="text-mist">Proof length</dt>
              <dd className="font-mono">{tree.levels.length - 1} hashes</dd>
            </div>
            <div>
              <dt className="text-mist">Root</dt>
              <dd className="truncate font-mono">{toHex(tree.root)}</dd>
            </div>
          </dl>
        )}
        <button className="btn" disabled={busy || !tree} onClick={submit}>
          Create and fund airdrop
        </button>
      </div>
      {created && (
        <div className="card space-y-2 !border-tide/60">
          <h3 className="font-semibold">Airdrop live</h3>
          <p className="text-sm text-mist">
            Publish this file (or host it and share <code>/airdrop?url=…</code>): claimers load it to build their proof. It contains only wallets and
            amounts.
          </p>
          <button className="btn" onClick={download}>
            Download airdrop file
          </button>
        </div>
      )}
    </div>
  );
}

function Claim({ account }: { account: UiWalletAccount }) {
  const signer = useSigner(account);
  const { busy, run } = useTx(signer);
  const search = useSearchParams();
  const [file, setFile] = useState<AirdropFile | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [dist, setDist] = useState<airdrop.Distributor | null>(null);
  const [mint, setMint] = useState<MintInfo | null>(null);

  const accept = (text: string) => {
    try {
      const f = JSON.parse(text) as AirdropFile;
      if (f.version !== 1 || !isAddress(f.distributor)) throw new Error('not a Tidelock airdrop file');
      setFile(f);
      setError(null);
    } catch (e) {
      setError((e as Error).message);
    }
  };

  useEffect(() => {
    const url = search.get('url');
    if (url && /^https:\/\//.test(url)) fetch(url).then((r) => r.text()).then(accept, (e) => setError(String(e)));
  }, [search]);

  useEffect(() => {
    if (!file) return;
    airdrop
      .fetchDistributor(rpc, file.distributor)
      .then(async (d) => {
        setDist(d.data);
        setMint(await fetchMint(d.data.mint));
      })
      .catch(() => setError('Distributor not found on this cluster (closed, or a different cluster).'));
  }, [file]);

  const entries: AirdropEntry[] = useMemo(() => file?.entries.map((e) => ({ claimant: address(e.claimant), amount: BigInt(e.amount) })) ?? [], [file]);
  const tree = useMemo(() => (entries.length ? new MerkleTree(entries) : null), [entries]);
  const index = tree?.indexOf(signer.address) ?? -1;
  const mine = index >= 0 ? entries[index] : undefined;
  const isVesting = dist ? dist.vestingProject !== DEFAULT_PUBKEY : false;
  const rootOk = tree && dist ? toHex(tree.root) === toHex(Uint8Array.from(dist.merkleRoot)) : true;

  const claim = () =>
    run('Claim airdrop', async () => {
      if (!tree || !dist || !mint || !mine || !file) throw new Error('nothing to claim');
      const base = {
        claimant: signer,
        distributor: file.distributor,
        bitmap: (await findClaimBitmapPda(file.distributor))[0],
        mint: mint.address,
        vault: (await findDistributorVaultPda(file.distributor))[0],
        tokenProgram: mint.tokenProgram,
        index: BigInt(index),
        amount: mine.amount,
        proof: tree.proof(index),
      };
      if (!isVesting) {
        const dest = await findAta(signer.address, mint.address, mint.tokenProgram);
        return [createAtaIdempotentIx(signer, dest, signer.address, mint.address, mint.tokenProgram), airdrop.getClaimInstruction({ ...base, destination: dest })];
      }
      const project = (await vesting.fetchProject(rpc, dist.vestingProject)).data;
      const [schedule] = await findSchedulePda(dist.vestingProject, signer.address, airdropScheduleId(file.distributor, index));
      return [
        airdrop.getClaimInstruction({
          ...base,
          vestingProgram: TIDELOCK_VESTING_PROGRAM_ADDRESS,
          vestingProject: dist.vestingProject,
          vestingVault: project.vault,
          schedule,
        }),
      ];
    });

  return (
    <div className="space-y-4">
      <div className="card space-y-3">
        <label className="label">Airdrop file</label>
        <input
          type="file"
          accept="application/json"
          className="text-sm"
          onChange={async (e) => {
            const f = e.target.files?.[0];
            if (f) accept(await f.text());
          }}
        />
        {error && <p className="text-sm text-coral">{error}</p>}
      </div>
      {file && dist && mint && (
        <div className="card space-y-4">
          <dl className="grid grid-cols-2 gap-3 text-sm md:grid-cols-4">
            <div>
              <dt className="text-xs text-mist">Distributor</dt>
              <dd>
                <a className="font-mono hover:text-tide" href={explorer('address', file.distributor)} target="_blank" rel="noreferrer">
                  {short(file.distributor)} ↗
                </a>
              </dd>
            </div>
            <div>
              <dt className="text-xs text-mist">Claimed</dt>
              <dd className="font-mono">
                {dist.numClaimed.toLocaleString()} / {dist.maxClaims.toLocaleString()}
              </dd>
            </div>
            <div>
              <dt className="text-xs text-mist">Type</dt>
              <dd>{isVesting ? `Vesting until ${date(dist.vesting.endTs)}` : 'Instant'}</dd>
            </div>
            <div>
              <dt className="text-xs text-mist">Closes</dt>
              <dd>{date(dist.closeTs)}</dd>
            </div>
          </dl>
          {!rootOk && <p className="text-sm text-coral">This file does not match the on-chain Merkle root. Do not trust it.</p>}
          {mine ? (
            <div className="flex flex-wrap items-center gap-4">
              <div>
                <div className="text-xs text-mist">Your allocation</div>
                <div className="font-mono text-2xl text-tide">{fmt(mine.amount, mint.decimals)}</div>
              </div>
              <button className="btn" disabled={busy || !rootOk || nowSecs() >= dist.closeTs} onClick={claim}>
                {isVesting ? 'Claim into vesting' : 'Claim'}
              </button>
            </div>
          ) : (
            <p className="text-sm text-mist">
              <span className="font-mono">{short(signer.address)}</span> is not in this airdrop.
            </p>
          )}
        </div>
      )}
    </div>
  );
}
