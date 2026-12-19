'use client';

import { vestingCurve, type ScheduleTerms } from '@tidelock/sdk';
import { dateShort } from '@/lib/format';

/** SVG area chart of a vesting curve with a "now" marker. */
export function VestingChart({ terms, now, released, height = 140 }: { terms: ScheduleTerms; now: bigint; released?: bigint; height?: number }) {
  const [from, to] =
    terms.kind === 'linear'
      ? [terms.startTs, terms.endTs]
      : [terms.milestones[0]!.ts - 86_400n, terms.milestones[terms.milestones.length - 1]!.ts + 86_400n];
  const pts = vestingCurve(terms, from, to, 80);
  const W = 600;
  const H = height;
  const x = (ts: bigint) => (Number(ts - from) / Number(to - from || 1n)) * W;
  const y = (v: bigint) => H - 8 - (Number(v) / Number(terms.total || 1n)) * (H - 16);
  const line = pts.map((p, i) => `${i ? 'L' : 'M'}${x(p.ts).toFixed(1)},${y(p.vested).toFixed(1)}`).join(' ');
  const nowX = Math.min(Math.max(x(now), 0), W);
  return (
    <figure>
      <svg viewBox={`0 0 ${W} ${H}`} className="w-full" role="img" aria-label="Vesting schedule chart">
        <defs>
          <linearGradient id="tideFill" x1="0" x2="0" y1="0" y2="1">
            <stop offset="0%" stopColor="#2dd4bf" stopOpacity="0.45" />
            <stop offset="100%" stopColor="#2dd4bf" stopOpacity="0" />
          </linearGradient>
        </defs>
        <path d={`${line} L${W},${H} L0,${H} Z`} fill="url(#tideFill)" />
        <path d={line} stroke="#2dd4bf" strokeWidth="2" fill="none" />
        {released !== undefined && released > 0n && (
          <line x1="0" x2={W} y1={y(released)} y2={y(released)} stroke="#fbbf24" strokeDasharray="4 4" strokeWidth="1" />
        )}
        <line x1={nowX} x2={nowX} y1="0" y2={H} stroke="#e6f4ff" strokeOpacity="0.5" strokeDasharray="3 3" />
        <text x={Math.min(nowX + 4, W - 30)} y="12" fill="#8fb0cc" fontSize="11">
          now
        </text>
      </svg>
      <figcaption className="mt-1 flex justify-between text-[11px] text-mist">
        <span>{dateShort(from)}</span>
        {released !== undefined && released > 0n && <span className="text-sand">— released</span>}
        <span>{dateShort(to)}</span>
      </figcaption>
    </figure>
  );
}
