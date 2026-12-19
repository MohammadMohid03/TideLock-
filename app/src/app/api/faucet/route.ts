import {
  AccountRole,
  address,
  appendTransactionMessageInstructions,
  createKeyPairSignerFromBytes,
  createTransactionMessage,
  getBase64EncodedWireTransaction,
  getSignatureFromTransaction,
  getU64Encoder,
  isAddress,
  pipe,
  setTransactionMessageFeePayerSigner,
  setTransactionMessageLifetimeUsingBlockhash,
  signTransactionMessageWithSigners,
  type Instruction,
} from '@solana/kit';
import { NextResponse } from 'next/server';
import { RPC_URL } from '@/lib/config';
import { confirm, fetchMint, findAta, rpc, ATA_PROGRAM, SYSTEM_PROGRAM } from '@/lib/solana';

export const runtime = 'nodejs';

/** Demo tokens per request (whole tokens). */
const DRIP = 10_000n;
const COOLDOWN_MS = 10 * 60_000;
const last = new Map<string, number>();

export async function POST(req: Request) {
  if (/mainnet/i.test(RPC_URL)) return NextResponse.json({ error: 'devnet only' }, { status: 403 });
  const secret = process.env.DEMO_FAUCET_SECRET;
  const mintAddr = process.env.NEXT_PUBLIC_DEMO_MINT;
  if (!secret || !mintAddr) return NextResponse.json({ error: 'Faucet is not configured on this deployment.' }, { status: 503 });

  const body = (await req.json().catch(() => ({}))) as { wallet?: string };
  if (!body.wallet || !isAddress(body.wallet)) return NextResponse.json({ error: 'Invalid wallet address' }, { status: 400 });
  const wallet = address(body.wallet);
  const prev = last.get(wallet) ?? 0;
  if (Date.now() - prev < COOLDOWN_MS) {
    return NextResponse.json({ error: 'One drip per wallet every 10 minutes.' }, { status: 429 });
  }
  last.set(wallet, Date.now());

  try {
    const authority = await createKeyPairSignerFromBytes(Uint8Array.from(JSON.parse(secret) as number[]));
    const mint = await fetchMint(address(mintAddr));
    const ata = await findAta(wallet, mint.address, mint.tokenProgram);
    const createAta: Instruction = {
      programAddress: ATA_PROGRAM,
      accounts: [
        { address: authority.address, role: AccountRole.WRITABLE_SIGNER, signer: authority } as never,
        { address: ata, role: AccountRole.WRITABLE },
        { address: wallet, role: AccountRole.READONLY },
        { address: mint.address, role: AccountRole.READONLY },
        { address: SYSTEM_PROGRAM, role: AccountRole.READONLY },
        { address: mint.tokenProgram, role: AccountRole.READONLY },
      ],
      data: new Uint8Array([1]),
    };
    const amount = DRIP * 10n ** BigInt(mint.decimals);
    const mintTo: Instruction = {
      programAddress: mint.tokenProgram,
      accounts: [
        { address: mint.address, role: AccountRole.WRITABLE },
        { address: ata, role: AccountRole.WRITABLE },
        { address: authority.address, role: AccountRole.READONLY_SIGNER, signer: authority } as never,
      ],
      data: new Uint8Array([7, ...getU64Encoder().encode(amount)]),
    };
    const { value: blockhash } = await rpc.getLatestBlockhash().send();
    const tx = await signTransactionMessageWithSigners(
      pipe(
        createTransactionMessage({ version: 0 }),
        (m) => setTransactionMessageFeePayerSigner(authority, m),
        (m) => setTransactionMessageLifetimeUsingBlockhash(blockhash, m),
        (m) => appendTransactionMessageInstructions([createAta, mintTo], m),
      ),
    );
    await rpc.sendTransaction(getBase64EncodedWireTransaction(tx), { encoding: 'base64' }).send();
    const sig = getSignatureFromTransaction(tx);
    await confirm(sig);
    return NextResponse.json({ signature: sig, amount: DRIP.toString(), mint: mint.address });
  } catch (e) {
    last.delete(wallet);
    console.error('faucet', e);
    return NextResponse.json({ error: 'Faucet transaction failed (is the faucet key funded with devnet SOL?)' }, { status: 502 });
  }
}
