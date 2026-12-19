import {
  appendTransactionMessageInstructions,
  createSolanaRpc,
  createTransactionMessage,
  fetchEncodedAccount,
  getAddressEncoder,
  getBase58Decoder,
  getProgramDerivedAddress,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signAndSendTransactionMessageWithSigners,
  AccountRole,
  type Address,
  type Instruction,
  type TransactionSendingSigner,
} from '@solana/kit';
import { RPC_URL } from './config';

export const rpc = createSolanaRpc(RPC_URL);

export const TOKEN_PROGRAM = 'TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA' as Address;
export const TOKEN_2022_PROGRAM = 'TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb' as Address;
export const ATA_PROGRAM = 'ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL' as Address;
export const SYSTEM_PROGRAM = '11111111111111111111111111111111' as Address;

export async function findAta(owner: Address, mint: Address, tokenProgram: Address): Promise<Address> {
  const enc = getAddressEncoder();
  const [ata] = await getProgramDerivedAddress({
    programAddress: ATA_PROGRAM,
    seeds: [enc.encode(owner), enc.encode(tokenProgram), enc.encode(mint)],
  });
  return ata;
}

/** Associated-token-account `CreateIdempotent`. */
export function createAtaIdempotentIx(
  payer: TransactionSendingSigner,
  ata: Address,
  owner: Address,
  mint: Address,
  tokenProgram: Address,
): Instruction {
  return {
    programAddress: ATA_PROGRAM,
    accounts: [
      { address: payer.address, role: AccountRole.WRITABLE_SIGNER, signer: payer } as never,
      { address: ata, role: AccountRole.WRITABLE },
      { address: owner, role: AccountRole.READONLY },
      { address: mint, role: AccountRole.READONLY },
      { address: SYSTEM_PROGRAM, role: AccountRole.READONLY },
      { address: tokenProgram, role: AccountRole.READONLY },
    ],
    data: new Uint8Array([1]),
  };
}

export interface MintInfo {
  address: Address;
  tokenProgram: Address;
  decimals: number;
  supply: bigint;
}

export async function fetchMint(mint: Address): Promise<MintInfo> {
  const acc = await fetchEncodedAccount(rpc, mint);
  if (!acc.exists) throw new Error('Mint not found on this cluster');
  if (acc.programAddress !== TOKEN_PROGRAM && acc.programAddress !== TOKEN_2022_PROGRAM) {
    throw new Error('Not a token mint');
  }
  const d = acc.data;
  const view = new DataView(d.buffer, d.byteOffset, d.byteLength);
  return {
    address: mint,
    tokenProgram: acc.programAddress,
    supply: view.getBigUint64(36, true),
    decimals: d[44] ?? 0,
  };
}

export async function tokenBalance(account: Address): Promise<bigint> {
  try {
    const r = await rpc.getTokenAccountBalance(account).send();
    return BigInt(r.value.amount);
  } catch {
    return 0n;
  }
}

/** Builds, signs (wallet) and sends one transaction; returns the signature. */
export async function sendIxs(signer: TransactionSendingSigner, ixs: Instruction[]): Promise<string> {
  const { value: blockhash } = await rpc.getLatestBlockhash().send();
  const msg = pipe(
    createTransactionMessage({ version: 0 }),
    (m) => setTransactionMessageFeePayerSigner(signer, m),
    (m) => setTransactionMessageLifetimeUsingBlockhash(blockhash, m),
    (m) => appendTransactionMessageInstructions(ixs, m),
  );
  const sig = getBase58Decoder().decode(await signAndSendTransactionMessageWithSigners(msg));
  await confirm(sig);
  return sig;
}

/** Waits until a signature is confirmed (or throws with its error). */
export async function confirm(sig: string, timeoutMs = 45_000): Promise<void> {
  const start = Date.now();
  while (Date.now() - start < timeoutMs) {
    const { value } = await rpc.getSignatureStatuses([sig as never]).send();
    const st = value[0];
    if (st?.err) throw new Error(`Transaction failed: ${JSON.stringify(st.err, (_, v) => (typeof v === 'bigint' ? Number(v) : v))}`);
    if (st && (st.confirmationStatus === 'confirmed' || st.confirmationStatus === 'finalized')) return;
    await new Promise((r) => setTimeout(r, 1_000));
  }
  throw new Error('Timed out waiting for confirmation');
}

export { explainTransactionError as errorMessage } from '@tidelock/sdk';

export const nowSecs = () => BigInt(Math.floor(Date.now() / 1000));
