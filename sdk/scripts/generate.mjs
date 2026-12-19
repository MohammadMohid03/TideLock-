// Generates typed clients for the three programs from their Anchor IDLs
// (repo `idl/`, produced by `anchor idl build`) with Codama, into
// src/generated/<program>.
import { cpSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { createFromRoot, updateDefinedTypesVisitor } from 'codama';
import { rootNodeFromAnchor } from '@codama/nodes-from-anchor';
import { renderVisitor } from '@codama/renderers-js';

const here = dirname(fileURLToPath(import.meta.url));
const idlDir = join(here, '..', '..', 'idl');
const outRoot = join(here, '..', 'src', 'generated');

for (const program of ['tidelock_vesting', 'tidelock_airdrop', 'tidelock_voter']) {
  const idl = JSON.parse(readFileSync(join(idlDir, `${program}.json`), 'utf8'));
  const codama = createFromRoot(rootNodeFromAnchor(idl));
  // The instruction-argument struct `ScheduleArgs` would collide with the
  // encoder input type Codama generates for the `Schedule` account.
  codama.update(updateDefinedTypesVisitor({ scheduleArgs: { name: 'scheduleParams' } }));
  const tmp = mkdtempSync(join(tmpdir(), 'codama-'));
  await codama.accept(
    renderVisitor(tmp, {
      formatCode: true,
      deleteFolderBeforeRendering: true,
      syncPackageJson: false,
      importExtension: 'js',
      kitImportStrategy: 'rootOnly',
    }),
  );
  const out = join(outRoot, program.replace('tidelock_', ''));
  rmSync(out, { recursive: true, force: true });
  cpSync(join(tmp, 'src', 'generated'), out, { recursive: true });
  rmSync(tmp, { recursive: true, force: true });
  console.log(`generated ${out}`);
}
