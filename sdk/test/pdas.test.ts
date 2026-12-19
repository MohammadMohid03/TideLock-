import { describe, expect, it } from 'vitest';
import { address } from '@solana/kit';
import { TIDELOCK_VESTING_PROGRAM_ADDRESS, TIDELOCK_AIRDROP_PROGRAM_ADDRESS, TIDELOCK_VOTER_PROGRAM_ADDRESS } from '../src/index.js';
import { findProjectPda, findSchedulePda, findVaultPda } from '../src/pdas.js';
import { findRegistrarPda as generatedRegistrar } from '../src/generated/voter/index.js';
import { findRegistrarPda } from '../src/pdas.js';

describe('program ids and PDAs', () => {
  it('uses the deployed program ids', () => {
    expect(TIDELOCK_VESTING_PROGRAM_ADDRESS).toBe('9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL');
    expect(TIDELOCK_AIRDROP_PROGRAM_ADDRESS).toBe('CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw');
    expect(TIDELOCK_VOTER_PROGRAM_ADDRESS).toBe('77CvB7QtUU2GMzs3jZAd2WXiAxyAU4t3KygMoi6ZzNi');
  });

  it('derives distinct, stable PDAs', async () => {
    const mint = address('So11111111111111111111111111111111111111112');
    const creator = address('4yyvSsUzx2PTx3Z48nQwW6hqy3kjKarzuPJp4RoVQBt');
    const [project] = await findProjectPda(mint, creator);
    const [vault] = await findVaultPda(project);
    const [s1] = await findSchedulePda(project, creator, 1);
    const [s2] = await findSchedulePda(project, creator, 2);
    expect(new Set([project, vault, s1, s2]).size).toBe(4);
    expect((await findProjectPda(mint, creator))[0]).toBe(project);
  });

  it('agrees with the Codama-generated PDA helper', async () => {
    const realm = address('So11111111111111111111111111111111111111112');
    const mint = address('4yyvSsUzx2PTx3Z48nQwW6hqy3kjKarzuPJp4RoVQBt');
    const ours = await findRegistrarPda(realm, mint);
    const gen = await generatedRegistrar({ realm, governingTokenMint: mint });
    expect(ours[0]).toBe(gen[0]);
  });
});

import { describeProgramError, explainTransactionError } from '../src/errors.js';

describe('errors', () => {
  it('maps codes and logs to names', () => {
    expect(describeProgramError('9LQosGsL13Knq2rUTswkuyegrdkDe4HHrmDQmWTUuTnL', 6007)?.name).toBe('NothingToClaim');
    const e = new Error('Simulation failed', {
      cause: { logs: ['Program CCtuhdeCfpRFnj3JSXTpniSzs7cYtzajoKYC8imoerSw failed: custom program error: 0x1770'] },
    });
    expect(explainTransactionError(e)).toMatch(/^\w+: /);
  });
});
