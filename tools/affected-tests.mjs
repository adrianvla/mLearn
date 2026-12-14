// Prints the Playwright command for the web tests a change affects (AGENTS.md "Tests").
// Usage: node tools/affected-tests.mjs [base-ref]   (default: changes against HEAD, including uncommitted)
import { execFileSync } from 'node:child_process';
import { readFileSync } from 'node:fs';

const map = JSON.parse(readFileSync('tests/web/affected.json', 'utf8'));
const sourceRoots = ['apps/', 'packages/', 'crates/', 'language-plugins/', 'tools/'];

/** Tags for one changed path: the longest mapped prefix wins; unmapped source code runs everything. */
export function tagsFor(file, mapping = map) {
  if (/^tests\/web\/.*\.spec\.ts$/.test(file)) return { spec: file };
  const prefix = Object.keys(mapping).filter(key => file === key || file.startsWith(`${key}/`))
    .sort((a, b) => b.length - a.length)[0];
  if (prefix) return { tags: mapping[prefix] };
  return sourceRoots.some(root => file.startsWith(root)) ? { tags: ['*'] } : { tags: [] };
}

export function selection(files, mapping = map) {
  const tags = new Set(), specs = new Set();
  for (const file of files) {
    const result = tagsFor(file, mapping);
    if (result.spec) specs.add(result.spec);
    for (const tag of result.tags ?? []) tags.add(tag);
  }
  if (tags.has('*')) return { all: true };
  return { tags: [...tags].sort(), specs: [...specs].sort() };
}

if (import.meta.url === `file://${process.argv[1]}`) {
  const base = process.argv[2] ?? 'HEAD';
  const changed = execFileSync('git', ['diff', '--name-only', base], { encoding: 'utf8' })
    .split('\n').concat(execFileSync('git', ['ls-files', '--others', '--exclude-standard'], { encoding: 'utf8' }).split('\n'))
    .filter(Boolean);
  const chosen = selection(changed);
  if (chosen.all) console.log('npx playwright test');
  else if (!chosen.tags.length && !chosen.specs.length) console.log('# no expensive web tests affected');
  else {
    if (chosen.tags.length) console.log(`npx playwright test --grep "${chosen.tags.join('|')}"`);
    if (chosen.specs.length) console.log(`npx playwright test ${chosen.specs.join(' ')}`);
  }
}
