import { WalletButton } from './WalletButton';

export function ConnectPrompt({ what }: { what: string }) {
  return (
    <div className="card flex flex-col items-start gap-3 sm:flex-row sm:items-center sm:justify-between">
      <p className="text-mist">Connect a wallet set to <b className="text-foam">Devnet</b> to {what}.</p>
      <WalletButton />
    </div>
  );
}
