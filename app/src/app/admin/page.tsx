'use client';

import { useCallback, useEffect, useMemo, useState } from 'react';
import { AccountRole, address, isAddress, type Address, type TransactionSendingSigner } from '@solana/kit';
import type { UiWalletAccount } from '@wallet-standard/react';
import {
  findProjectPda,
  findSchedulePda,
  findStakePositionPda,
  parseAirdropCsv,
  parseAmount,
  validateLinear,
  vesting,
} from '@tidelock/sdk';
import { ConnectPrompt } from '@/components/ConnectPrompt';
import { projectsOfAdmin, schedulesOfProject, type ScheduleAccount } from '@/lib/schedules';
import { createAtaIdempotentIx, fetchMint, findAta, nowSecs, rpc, tokenBalance, type MintInfo } from '@/lib/solana';
import { useAccount, useSigner, useTx } from '@/lib/useSigner';
import { date, fmt, short, toLocalInput, toUnix } from '@/lib/format';
import { explorer } from '@/lib/config';

type ProjectRow = { address: Address; data: vesting.Project };

export default function AdminPage() {
  const account = useAccount();
  return (
    <div className="space-y-8">
      <section className="pt-6">
        <h1 className="text-3xl font-bold">Launch console</h1>
        <p className="mt-1 text-mist">
          Create a vesting project for your token, fund its vault, and set up team, investor and advisor schedules one by one or from a CSV.
        </p>
      </section>
      {account ? <Admin account={account} /> : <ConnectPrompt what="manage your projects" />}
    </div>
  );
}

function Admin({ account }: { account: UiWalletAccount }) {
  const signer = useSigner(account);
  const { busy, run } = useTx(signer);
  const [projects, setProjects] = useState<ProjectRow[] | null>(null);
  const [selected, setSelected] = useState<Address | null>(null);
  const [mintInput, setMintInput] = useState('');

  const load = useCallback(async () => {
    const list = await projectsOfAdmin(account.address as Address).catch(() => []);
    setProjects(list);
    setSelected((cur) => cur ?? list[0]?.address ?? null);
  }, [account.address]);
  useEffect(() => void load(), [load]);

  const create = () =>
    run('Create project', async () => {
      const mint = await fetchMint(address(mintInput));
      const treasury = await findAta(signer.address, mint.address, mint.tokenProgram);
      return [
        createAtaIdempotentIx(signer, treasury, signer.address, mint.address, mint.tokenProgram),
        await vesting.getCreateProjectInstructionAsync({
          payer: signer,
          admin: signer,
          mint: mint.address,
          treasury,
          tokenProgram: mint.tokenProgram,
        }),
      ];
    }).then(async (sig) => {
      if (!sig) return;
      const [p] = await findProjectPda(address(mintInput), signer.address);
      setSelected(p);
      await load();
    });

  const project = projects?.find((p) => p.address === selected);

  return (
    <div className="space-y-6">
      <div className="card space-y-3">
        <h2 className="font-semibold">New project</h2>
        <p className="text-sm text-mist">
          One project per token mint and admin. SPL Token and Token-2022 (including transfer-fee mints) are supported; mints with a permanent delegate or a
          transfer hook are refused because they could drain the vault. No token yet? Get the demo token on the faucet page.
        </p>
        <div className="flex flex-col gap-2 sm:flex-row">
          <input className="field font-mono" placeholder="Token mint address" value={mintInput} onChange={(e) => setMintInput(e.target.value.trim())} />
          <button className="btn shrink-0" disabled={busy || !isAddress(mintInput)} onClick={create}>
            Create project
          </button>
        </div>
      </div>

      {projects && projects.length > 0 && (
        <div className="flex flex-wrap gap-2">
          {projects.map((p) => (
            <button key={p.address} className={p.address === selected ? 'btn' : 'btn-ghost'} onClick={() => setSelected(p.address)}>
              Mint {short(p.data.mint)}
            </button>
          ))}
        </div>
      )}
      {project && <ProjectPanel key={project.address} project={project} signer={signer} onChange={load} />}
    </div>
  );
}

function ProjectPanel({ project, signer, onChange }: { project: ProjectRow; signer: TransactionSendingSigner; onChange: () => void }) {
  const { busy, run } = useTx(signer);
  const p = project.data;
  const [mint, setMint] = useState<MintInfo | null>(null);
  const [vaultBalance, setVaultBalance] = useState(0n);
  const [wallet, setWallet] = useState(0n);
  const [schedules, setSchedules] = useState<ScheduleAccount[]>([]);
  const [fund, setFund] = useState('');

  const refresh = useCallback(async () => {
    const m = await fetchMint(p.mint);
    setMint(m);
    setVaultBalance(await tokenBalance(p.vault));
    setWallet(await tokenBalance(await findAta(signer.address, m.address, m.tokenProgram)));
    setSchedules((await schedulesOfProject(project.address)).sort((a, b) => Number(a.data.id - b.data.id)));
  }, [p.mint, p.vault, project.address, signer.address]);
  useEffect(() => void refresh(), [refresh]);

  if (!mint) return <div className="card animate-pulse text-mist">Loading project…</div>;
  const d = mint.decimals;
  const after = () => {
    onChange();
    void refresh();
  };

  const fundVault = () =>
    run('Fund vault', async () => [
      vesting.getFundVaultInstruction({
        funder: signer,
        project: project.address,
        mint: mint.address,
        vault: p.vault,
        source: await findAta(signer.address, mint.address, mint.tokenProgram),
        tokenProgram: mint.tokenProgram,
        amount: parseAmount(fund, d),
      }),
    ]).then(after);

  return (
    <div className="space-y-6">
      <div className="card">
        <div className="flex flex-wrap items-baseline justify-between gap-2">
          <h2 className="font-semibold">
            Project{' '}
            <a className="font-mono text-sm text-tide" href={explorer('address', project.address)} target="_blank" rel="noreferrer">
              {short(project.address, 6)} ↗
            </a>
          </h2>
          <span className="text-xs text-mist">
            {mint.tokenProgram.startsWith('Tokenz') ? 'Token-2022' : 'SPL Token'}
            {p.hasTransferFee ? ' · transfer fee' : ''} · {d} decimals
          </span>
        </div>
        <dl className="mt-4 grid grid-cols-2 gap-4 text-sm md:grid-cols-5">
          <Kpi label="Vault balance" value={fmt(vaultBalance, d)} />
          <Kpi label="Unallocated" value={fmt(p.unallocated, d)} accent />
          <Kpi label="Owed to schedules" value={fmt(p.obligated, d)} />
          <Kpi label="Released" value={fmt(p.totalReleased, d)} />
          <Kpi label="Clawed back" value={fmt(p.totalClawedBack, d)} />
        </dl>
        <div className="mt-5 flex flex-col gap-2 sm:flex-row sm:items-end">
          <div className="grow">
            <label className="label">Deposit tokens into the vault (wallet: {fmt(wallet, d)})</label>
            <input className="field" placeholder="Amount" value={fund} onChange={(e) => setFund(e.target.value)} />
          </div>
          <button className="btn" disabled={busy || !fund} onClick={fundVault}>
            Fund vault
          </button>
        </div>
      </div>

      <ScheduleForm project={project} mint={mint} signer={signer} nextId={p.schedulesCreated + 1n} onDone={after} />
      <CsvBatch project={project} mint={mint} signer={signer} nextId={p.schedulesCreated + 1n} onDone={after} />

      <div className="card overflow-x-auto">
        <h2 className="mb-3 font-semibold">Schedules ({schedules.length})</h2>
        <table className="w-full text-left text-sm">
          <thead className="text-xs text-mist">
            <tr>
              <th className="py-2">#</th>
              <th>Beneficiary</th>
              <th>Total</th>
              <th>Released</th>
              <th>Ends</th>
              <th />
            </tr>
          </thead>
          <tbody>
            {schedules.map((s) => (
              <ScheduleRow key={s.address} s={s} project={project} mint={mint} signer={signer} onDone={after} />
            ))}
          </tbody>
        </table>
      </div>
    </div>
  );
}

function ScheduleRow({
  s,
  project,
  mint,
  signer,
  onDone,
}: {
  s: ScheduleAccount;
  project: ProjectRow;
  mint: MintInfo;
  signer: TransactionSendingSigner;
  onDone: () => void;
}) {
  const { busy, run } = useTx(signer);
  const d = s.data;
  const revoke = () =>
    run('Revoke', async () => {
      const [stakePool] = await vesting.findStakePoolPda({ project: project.address });
      const [stakePosition] = await findStakePositionPda(s.address);
      const staked = (await vesting.fetchMaybeStakePosition(rpc, stakePosition)).exists;
      const extra = staked
        ? {
            stakePool,
            stakePosition,
            rewardVault: (await vesting.findRewardVaultPda({ project: project.address }))[0],
            stakeOwner: d.beneficiary,
            rewardDestination: await findAta(d.beneficiary, mint.address, mint.tokenProgram),
          }
        : {};
      return [
        ...(staked ? [createAtaIdempotentIx(signer, extra.rewardDestination!, d.beneficiary, mint.address, mint.tokenProgram)] : []),
        vesting.getRevokeInstruction({
          admin: signer,
          project: project.address,
          schedule: s.address,
          mint: mint.address,
          vault: project.data.vault,
          treasury: project.data.treasury,
          tokenProgram: mint.tokenProgram,
          ...extra,
        }),
      ];
    }).then(onDone);
  return (
    <tr className="border-t border-line">
      <td className="py-2 font-mono">{d.id.toString()}</td>
      <td className="font-mono">
        <a href={explorer('address', s.address)} target="_blank" rel="noreferrer" className="hover:text-tide">
          {short(d.beneficiary)}
        </a>
      </td>
      <td className="font-mono">{fmt(d.total - d.clawedBack, mint.decimals)}</td>
      <td className="font-mono">{fmt(d.released, mint.decimals)}</td>
      <td className="text-mist">{d.kind === vesting.ScheduleKind.Linear ? date(d.endTs) : date(d.milestones[d.milestones.length - 1]!.ts)}</td>
      <td className="text-right">
        {d.revokedAt > 0n ? (
          <span className="text-xs text-coral">revoked</span>
        ) : d.revocable ? (
          <button className="btn-ghost !py-1 text-xs" disabled={busy} onClick={revoke}>
            Revoke
          </button>
        ) : (
          <span className="text-xs text-mist">irrevocable</span>
        )}
      </td>
    </tr>
  );
}

const DAY = 86_400n;

function ScheduleForm({
  project,
  mint,
  signer,
  nextId,
  onDone,
}: {
  project: ProjectRow;
  mint: MintInfo;
  signer: TransactionSendingSigner;
  nextId: bigint;
  onDone: () => void;
}) {
  const { busy, run } = useTx(signer);
  const now = nowSecs();
  const [beneficiary, setBeneficiary] = useState('');
  const [amount, setAmount] = useState('');
  const [start, setStart] = useState(toLocalInput(now));
  const [cliffDays, setCliffDays] = useState('90');
  const [months, setMonths] = useState('12');
  const [period, setPeriod] = useState<'0' | '86400' | '2592000'>('86400');
  const [revocable, setRevocable] = useState(true);

  const params = useMemo(() => {
    try {
      const s = toUnix(start);
      const end = s + BigInt(Math.round(Number(months) * 30)) * DAY;
      const cliff = s + BigInt(Math.round(Number(cliffDays))) * DAY;
      return { start: s, cliff, end, ok: validateLinear(s, cliff, end, BigInt(period)) };
    } catch {
      return null;
    }
  }, [start, cliffDays, months, period]);

  const submit = () =>
    run('Create schedule', async () => {
      const b = address(beneficiary);
      const [schedule] = await findSchedulePda(project.address, b, nextId);
      return [
        vesting.getCreateScheduleInstruction({
          payer: signer,
          admin: signer,
          project: project.address,
          schedule,
          args: {
            beneficiary: b,
            id: nextId,
            total: parseAmount(amount, mint.decimals),
            kind: vesting.ScheduleKind.Linear,
            startTs: params!.start,
            cliffTs: params!.cliff,
            endTs: params!.end,
            periodSecs: BigInt(period),
            milestones: [],
            revocable,
          },
        }),
      ];
    }).then(onDone);

  return (
    <div className="card space-y-4">
      <h2 className="font-semibold">New schedule</h2>
      <div className="grid gap-3 md:grid-cols-3">
        <div className="md:col-span-2">
          <label className="label">Beneficiary wallet</label>
          <input className="field font-mono" value={beneficiary} onChange={(e) => setBeneficiary(e.target.value.trim())} />
        </div>
        <div>
          <label className="label">Amount (from unallocated)</label>
          <input className="field" value={amount} onChange={(e) => setAmount(e.target.value)} />
        </div>
        <div>
          <label className="label">Start</label>
          <input className="field" type="datetime-local" value={start} onChange={(e) => setStart(e.target.value)} />
        </div>
        <div>
          <label className="label">Cliff (days after start)</label>
          <input className="field" value={cliffDays} onChange={(e) => setCliffDays(e.target.value)} />
        </div>
        <div>
          <label className="label">Duration (months of 30 days)</label>
          <input className="field" value={months} onChange={(e) => setMonths(e.target.value)} />
        </div>
        <div>
          <label className="label">Unlock steps</label>
          <select className="field" value={period} onChange={(e) => setPeriod(e.target.value as typeof period)}>
            <option value="0">Continuous (every second)</option>
            <option value="86400">Daily</option>
            <option value="2592000">Every 30 days</option>
          </select>
        </div>
        <label className="flex items-center gap-2 self-end pb-2 text-sm">
          <input type="checkbox" checked={revocable} onChange={(e) => setRevocable(e.target.checked)} /> Revocable (admin can claw back unvested tokens)
        </label>
      </div>
      {params && !params.ok && <p className="text-sm text-coral">Cliff must fall between start and end.</p>}
      <button className="btn" disabled={busy || !isAddress(beneficiary) || !amount || !params?.ok} onClick={submit}>
        Create schedule #{nextId.toString()}
      </button>
    </div>
  );
}

const BATCH = 4;

function CsvBatch({
  project,
  mint,
  signer,
  nextId,
  onDone,
}: {
  project: ProjectRow;
  mint: MintInfo;
  signer: TransactionSendingSigner;
  nextId: bigint;
  onDone: () => void;
}) {
  const { busy, run } = useTx(signer);
  const [text, setText] = useState('');
  const [cliffDays, setCliffDays] = useState('180');
  const [months, setMonths] = useState('24');
  const [progress, setProgress] = useState<string | null>(null);
  const parsed = useMemo(() => (text.trim() ? parseAirdropCsv(text, mint.decimals) : null), [text, mint.decimals]);

  const submit = async () => {
    if (!parsed) return;
    const start = nowSecs();
    const cliff = start + BigInt(Number(cliffDays)) * DAY;
    const end = start + BigInt(Number(months) * 30) * DAY;
    let id = nextId;
    for (let i = 0; i < parsed.entries.length; i += BATCH) {
      const chunk = parsed.entries.slice(i, i + BATCH);
      setProgress(`Batch ${i / BATCH + 1} of ${Math.ceil(parsed.entries.length / BATCH)}`);
      const firstId = id;
      id += BigInt(chunk.length);
      const ok = await run(`Schedules ${i + 1}–${i + chunk.length}`, async () => {
        const args = chunk.map((e, j) => ({
          beneficiary: e.claimant,
          id: firstId + BigInt(j),
          total: e.amount,
          kind: vesting.ScheduleKind.Linear,
          startTs: start,
          cliffTs: cliff,
          endTs: end,
          periodSecs: DAY,
          milestones: [],
          revocable: true,
        }));
        const pdas = await Promise.all(args.map(async (a) => (await findSchedulePda(project.address, a.beneficiary, a.id))[0]));
        const ix = vesting.getCreateSchedulesInstruction({ payer: signer, admin: signer, project: project.address, args });
        return [{ ...ix, accounts: [...ix.accounts, ...pdas.map((a) => ({ address: a, role: AccountRole.WRITABLE }))] }];
      });
      if (!ok) break;
    }
    setProgress(null);
    onDone();
  };

  return (
    <div className="card space-y-3">
      <h2 className="font-semibold">Batch from CSV</h2>
      <p className="text-sm text-mist">
        One <code>wallet,amount</code> per line. Every row gets the same cliff and duration, unlocking daily, and is revocable. Sent {BATCH} schedules per
        transaction.
      </p>
      <textarea className="field h-32 font-mono text-xs" placeholder={'wallet,amount\n7xKX…,25000\n9aQm…,12500.5'} value={text} onChange={(e) => setText(e.target.value)} />
      <div className="grid gap-3 sm:grid-cols-3">
        <div>
          <label className="label">Cliff (days)</label>
          <input className="field" value={cliffDays} onChange={(e) => setCliffDays(e.target.value)} />
        </div>
        <div>
          <label className="label">Duration (months)</label>
          <input className="field" value={months} onChange={(e) => setMonths(e.target.value)} />
        </div>
        <div className="self-end text-sm text-mist">
          {parsed && (
            <>
              {parsed.entries.length} rows · {fmt(parsed.total, mint.decimals)} tokens
              {parsed.errors.length > 0 && <span className="text-coral"> · {parsed.errors.length} errors</span>}
            </>
          )}
        </div>
      </div>
      {parsed?.errors.slice(0, 5).map((e) => (
        <p key={e.line} className="text-xs text-coral">
          line {e.line}: {e.message}
        </p>
      ))}
      <button className="btn" disabled={busy || !parsed || parsed.entries.length === 0 || parsed.errors.length > 0} onClick={submit}>
        {progress ?? `Create ${parsed?.entries.length ?? 0} schedules`}
      </button>
    </div>
  );
}

function Kpi({ label, value, accent }: { label: string; value: string; accent?: boolean }) {
  return (
    <div>
      <dt className="text-xs text-mist">{label}</dt>
      <dd className={`font-mono text-lg ${accent ? 'text-tide' : ''}`}>{value}</dd>
    </div>
  );
}
