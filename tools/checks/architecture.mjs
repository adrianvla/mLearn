import { readdir, readFile, writeFile } from 'node:fs/promises';
import { existsSync } from 'node:fs';
import path from 'node:path';
import { checkSource, countTexts, textsRatchet } from './policy.mjs';

const failures = [];
const texts = { jsx: 0, strings: 0, formats: 0 };
async function scan(directory) {
  if (!existsSync(directory)) return;
  for (const entry of await readdir(directory, { withFileTypes: true })) {
    if (['node_modules', 'dist', 'generated', '.expo', 'assets', 'tests'].includes(entry.name)) continue;
    const file = path.join(directory, entry.name);
    if (entry.isDirectory()) await scan(file);
    else if (/\.[jt]sx?$/.test(file) && !/\.(?:test|spec)\./.test(file)) {
      const source = await readFile(file, 'utf8');
      failures.push(...checkSource(file, source));
      for (const [kind, count] of Object.entries(countTexts(file, source))) texts[kind] += count;
    }
  }
}
await scan('apps/client/src');
await scan('packages');
const left = new URL('./texts-left.json', import.meta.url);
const kept = JSON.parse(await readFile(left, 'utf8'));
if (process.argv.includes('--keep') && Object.keys(kept).every(kind => texts[kind] <= kept[kind])) await writeFile(left, `${JSON.stringify(texts, null, 2)}\n`);
else failures.push(...textsRatchet(texts, kept));
if (failures.length) {
  console.error(failures.join('\n'));
  process.exitCode = 1;
} else console.log(`Architecture boundaries passed. Texts outside the catalogue: ${Object.entries(texts).map(([kind, count]) => `${count} ${kind}`).join(', ')}.`);
