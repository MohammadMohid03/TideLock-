import { PROGRAM_ERRORS } from './generated/errorTable.js';

export { PROGRAM_ERRORS };

/** Name and message of a Tidelock program error code, if known. */
export function describeProgramError(programAddress: string, code: number): { name: string; message: string } | null {
  const e = PROGRAM_ERRORS[programAddress]?.[code];
  return e ? { name: e[0], message: e[1] } : null;
}

/**
 * Best-effort extraction of a readable error from a failed transaction or
 * simulation (kit SolanaError, wallet errors, raw logs).
 */
export function explainTransactionError(error: unknown): string {
  const seen = new Set<unknown>();
  const texts: string[] = [];
  const walk = (e: unknown) => {
    if (!e || seen.has(e)) return;
    seen.add(e);
    if (e instanceof Error) texts.push(e.message);
    if (typeof e === 'object') {
      const o = e as Record<string, unknown>;
      if (Array.isArray(o.logs)) texts.push(...(o.logs as string[]));
      walk(o.cause);
      walk(o.context);
    }
    if (typeof e === 'string') texts.push(e);
  };
  walk(error);
  try {
    texts.push(JSON.stringify(error, (_, v) => (typeof v === 'bigint' ? v.toString() : v)));
  } catch {
    /* circular */
  }
  const all = texts.join('\n');
  const anchor = /Error Code: (\w+)\. Error Number: \d+\. Error Message: ([^.\n"]+)/.exec(all);
  if (anchor) return `${anchor[1]}: ${anchor[2]}`;
  const prog = /Program (\w{32,44}) failed: custom program error: 0x([0-9a-f]+)/i.exec(all);
  if (prog) {
    const d = describeProgramError(prog[1]!, parseInt(prog[2]!, 16));
    if (d) return `${d.name}: ${d.message}`;
  }
  const code = /"code":(\d{4,})/.exec(all) ?? /custom program error: 0x([0-9a-f]+)/i.exec(all);
  if (code) {
    const n = code[0].includes('0x') ? parseInt(code[1]!, 16) : Number(code[1]);
    for (const table of Object.values(PROGRAM_ERRORS)) {
      const e = table[n];
      if (e) return `${e[0]}: ${e[1]}`;
    }
  }
  return error instanceof Error ? error.message : String(error);
}
