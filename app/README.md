# Tidelock dashboard

Next.js 16 (App Router) + Tailwind v4 + `@solana/kit` with Wallet Standard
(Phantom, Solflare, Backpack…). **Devnet only**: the app refuses to start
against a mainnet RPC.

| Page | What it does |
|---|---|
| `/` | Overview and program ids |
| `/investor` | Your schedules with vesting charts, claim, stake locked tokens, list a position for sale; OTC market |
| `/admin` | Create a project for a mint, fund the vault, create schedules (form or CSV batch), revoke |
| `/airdrop` | Build a Merkle airdrop from CSV (instant or vesting), download the claim file; claim with a file or `?url=` |
| `/faucet` | Devnet SOL link and the TIDE demo token (`/api/faucet`, server-side mint authority) |

## Run

```sh
cp app/.env.example app/.env.local   # fill in the demo mint + faucet key
npm install
npm run app:dev                      # http://localhost:3000
```

To use a local validator instead of devnet:
`scripts/localnet.sh` (WSL) and `NEXT_PUBLIC_RPC_URL=http://127.0.0.1:8899`,
`NEXT_PUBLIC_CLUSTER=localnet`.

## Deploy (Vercel)

Live at **https://tidelock-sepia.vercel.app**. Every push to `main` deploys to production through the
Vercel GitHub integration.

1. Import the GitHub repo in Vercel, set **Root Directory** to `app`
   (framework: Next.js; the npm workspace is detected, `prebuild` builds the SDK).
2. Environment variables: `NEXT_PUBLIC_RPC_URL`, `NEXT_PUBLIC_CLUSTER=devnet`,
   `NEXT_PUBLIC_DEMO_MINT`, and `DEMO_FAUCET_SECRET` (the demo mint
   authority's devnet keypair as a JSON byte array; keep it funded with a
   little devnet SOL for account rent).

Or from the CLI, at the repo root (not in `app/`, which would leave the SDK
workspace out of the upload): `npx vercel link`, set the project's Root
Directory to `app`, then `npx vercel --prod`. `.vercelignore` keeps keys and
local env files out of CLI uploads.
