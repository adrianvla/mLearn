import { readdir, readFile, writeFile } from 'node:fs/promises';
import { english, translated } from '../../packages/texts/src/languages';
import { keysOf, problems, unlisted, type Catalogue } from './catalogue';

const output = 'packages/texts/src/keys.generated.ts';
const source = english as Catalogue;
const wrong = [...unlisted(await readdir('packages/texts/catalogue'), ['en', ...Object.keys(translated)]), ...problems(source, translated as Record<string, Catalogue>)];
if (!wrong.length && process.argv.includes('--check')) {
  if (await readFile(output, 'utf8').catch(() => '') !== keysOf(source)) wrong.push('The keys are older than the catalogue. Run npm run texts.');
} else if (!wrong.length) await writeFile(output, keysOf(source));
if (wrong.length) { console.error(wrong.join('\n')); process.exitCode = 1; } else console.log(`${Object.keys(source).length} texts in the catalogue.`);
