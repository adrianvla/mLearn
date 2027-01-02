import { readdir, readFile, writeFile } from 'node:fs/promises';
import { english, translated } from '../../packages/texts/src/languages';
import { keysOf, permissionsOf, problems, startTextsOf, unlisted, type Catalogue } from './catalogue';

const source = english as Catalogue;
const outputs = [['packages/texts/src/keys.generated.ts', keysOf], ['apps/desktop/src-tauri/Info.plist', permissionsOf], ['apps/desktop/src-tauri/src/startup/texts.rs',
  (catalogue: Catalogue) => startTextsOf(catalogue, translated as Record<string, Catalogue>)]] as const;
const wrong = [...unlisted(await readdir('packages/texts/catalogue'), ['en', ...Object.keys(translated)]), ...problems(source, translated as Record<string, Catalogue>)];
if (!wrong.length) for (const [output, made] of outputs) {
  if (!process.argv.includes('--check')) await writeFile(output, made(source));
  else if (await readFile(output, 'utf8').catch(() => '') !== made(source)) wrong.push(`${output} is older than the catalogue. Run npm run texts.`);
}
if (wrong.length) { console.error(wrong.join('\n')); process.exitCode = 1; } else console.log(`${Object.keys(source).length} texts in the catalogue.`);
