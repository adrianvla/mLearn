import { readFile, writeFile } from 'node:fs/promises';
import { keysOf, problems, type Catalogue } from './catalogue';

const read = async (language: string) => JSON.parse(await readFile(`packages/texts/catalogue/${language}.json`, 'utf8')) as Catalogue;
const english = await read('en');
const translations = Object.fromEntries(await Promise.all(['de', 'fr', 'ja', 'ru'].map(async language => [language, await read(language)] as const)));
const output = 'packages/texts/src/keys.generated.ts';
const wrong = problems(english, translations);
if (!wrong.length && process.argv.includes('--check')) {
  if (await readFile(output, 'utf8').catch(() => '') !== keysOf(english)) wrong.push('The keys are older than the catalogue. Run npm run texts.');
} else if (!wrong.length) await writeFile(output, keysOf(english));
if (wrong.length) { console.error(wrong.join('\n')); process.exitCode = 1; } else console.log(`${Object.keys(english).length} texts in the catalogue.`);
