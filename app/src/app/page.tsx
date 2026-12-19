import Link from 'next/link';
import { TIDELOCK_AIRDROP_PROGRAM_ADDRESS, TIDELOCK_VESTING_PROGRAM_ADDRESS, TIDELOCK_VOTER_PROGRAM_ADDRESS } from '@tidelock/sdk';
import { explorer } from '@/lib/config';

const FEATURES = [
  {
    title: 'Vesting with clawback',
    body: 'Linear (cliff, per-second or stepped) and milestone schedules. Revocable grants send unvested tokens back to the treasury in one instruction.',
  },
  {
    title: 'Stake while you vest',
    body: 'Locked tokens earn rewards. Longer locks earn up to 5× weight. Emission can never exceed what the project deposited.',
  },
  {
    title: 'OTC market for positions',
    body: 'Sell a vesting position for USDC or any token. The buyer takes it over with the same cliff, dates and clawback rules.',
  },
  {
    title: 'Merkle airdrops',
    body: '10,000 wallets for about 0.006 SOL of rent: one bit per claimant. Claims pay out instantly or go straight into a vesting schedule.',
  },
  {
    title: 'DAO voting power',
    body: 'A Realms voter-weight plugin. Locked and staked tokens count toward votes, multiplied by the lock.',
  },
  {
    title: 'Token-2022 aware',
    body: 'Transfer-fee mints are measured, not assumed. Mints with a permanent delegate or transfer hook are refused.',
  },
];

const PROGRAMS = [
  ['tidelock_vesting', TIDELOCK_VESTING_PROGRAM_ADDRESS],
  ['tidelock_airdrop', TIDELOCK_AIRDROP_PROGRAM_ADDRESS],
  ['tidelock_voter', TIDELOCK_VOTER_PROGRAM_ADDRESS],
] as const;

export default function Home() {
  return (
    <div className="space-y-16 pt-10">
      <section className="max-w-3xl space-y-5">
        <h1 className="text-4xl font-bold leading-tight md:text-5xl">
          Token launches without the <span className="text-tide">spreadsheet</span>.
        </h1>
        <p className="text-lg text-mist">
          Tidelock puts the whole post-TGE lifecycle on Solana: team and investor vesting, clawbacks, staking of locked tokens, OTC sales of positions,
          airdrops and governance. Three Anchor programs, a typed SDK, and this console.
        </p>
        <div className="flex flex-wrap gap-3">
          <Link className="btn" href="/faucet">
            Try it on devnet
          </Link>
          <Link className="btn-ghost" href="/admin">
            Launch console
          </Link>
          <Link className="btn-ghost" href="/investor">
            My vesting
          </Link>
        </div>
      </section>

      <section className="grid gap-4 md:grid-cols-3">
        {FEATURES.map((f) => (
          <div key={f.title} className="card">
            <h3 className="font-semibold">{f.title}</h3>
            <p className="mt-2 text-sm text-mist">{f.body}</p>
          </div>
        ))}
      </section>

      <section className="card">
        <h2 className="font-semibold">Programs on devnet</h2>
        <ul className="mt-3 space-y-2 text-sm">
          {PROGRAMS.map(([name, id]) => (
            <li key={name} className="flex flex-wrap justify-between gap-2">
              <span className="text-mist">{name}</span>
              <a className="font-mono hover:text-tide" href={explorer('address', id)} target="_blank" rel="noreferrer">
                {id} ↗
              </a>
            </li>
          ))}
        </ul>
        <p className="mt-4 text-xs text-mist">
          Tested with LiteSVM (unit, integration and stateful fuzzing of every invariant). Unaudited: devnet demo only.
        </p>
      </section>
    </div>
  );
}
