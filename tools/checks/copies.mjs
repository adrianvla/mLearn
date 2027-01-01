// Lists the copied blocks a change adds. It fails only when there are more than before and nobody wrote
// down why, in docs/development/copies.md. What counts as a copy: docs/development/working.md.
import { execFile } from 'node:child_process';
import { appendFile, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { promisify } from 'node:util';

const run = promisify(execFile);
const repository = fileURLToPath(new URL('../..', import.meta.url));
const baseline = new URL('./copies.json', import.meta.url);
const jscpd = createRequire(import.meta.url).resolve('jscpd/package.json');

const formats = ['rust', 'typescript', 'tsx', 'javascript', 'python', 'swift', 'kotlin', 'java', 'objectivec', 'powershell', 'bash', 'css', 'sql'];
// Nobody writes these by hand, or they are not ours.
const leftOut = ['**/node_modules/**', '**/target/**', '**/dist/**', '**/vendor/**', '**/fixtures/**', '**/generated/**', '**/*.generated.*', 'packages/contracts/src/generated.ts', '**/.expo/**', '.mlearn/**', '.omo/**'];
const tests = ['tests/**', 'test/**', '*.test.*', '*.spec.*', 'tests.rs', '*_tests.rs', 'test_*.py'];
const code = ['--ignore', [...leftOut, ...tests.map(one => `**/${one}`)].join()];

/** How each kind of copy is looked for, and how long a block has to be to count. */
export const scans = {
  code: { tokens: 70, lines: 8, options: ['--min-tokens', '70', '--min-lines', '8', ...code] },
  // Every name may stand for another one, and a few lines may differ. Short lists look alike then, so the block is longer.
  renamed: { tokens: 150, lines: 15, options: ['--min-tokens', '50', '--min-lines', '5', '--ignore-identifiers', '--max-gap-lines', '5', ...code] },
  // The cases of a test are meant to look alike.
  tests: { tokens: 150, lines: 15, options: ['--min-tokens', '150', '--min-lines', '15', '--ignore', leftOut.join(), '--pattern', `**/{${tests.join()}}`] },
};

/** Every copied block under a folder. */
export async function copies(root, name) {
  const output = await mkdtemp(path.join(tmpdir(), 'copies-'));
  const { tokens, lines, options } = scans[name];
  try {
    const { bin } = JSON.parse(await readFile(jscpd, 'utf8'));
    await run(process.execPath, [path.join(path.dirname(jscpd), bin.jscpd), '.', ...options, '--format', formats.join(),
      '--fail-on-empty', '--reporters', 'json', '--output', output, '--no-tips', '--silent'], { cwd: root });
    const { duplicates } = JSON.parse(await readFile(path.join(output, 'jscpd-report.json'), 'utf8'));
    const place = file => ({ file: file.name, lines: `${file.start}-${file.end}` });
    // What is the same to the letter is found by the other scan already.
    const counts = one => one.tokens >= tokens && one.lines >= lines && (name !== 'renamed' || one.kind !== 'exact');
    return duplicates.filter(counts).map(one => ({ places: [place(one.firstFile), place(one.secondFile)], lines: one.lines }));
  } finally {
    await rm(output, { recursive: true });
  }
}

const pair = files => [...files].sort().join(' = ');

/** The rows of copies.md: two files, how many blocks they share, and why that is right. */
export function reasons(text) {
  const row = /^\| `([^`]+)` \| `([^`]+)` \| (\d+) \| (.*\S.*) \|$/gm;
  return Object.fromEntries([...text.matchAll(row)].map(([, one, other, blocks]) => [pair([one, other]), Number(blocks)]));
}

/** What is there without a reason, by pair of files; the pairs that share more than before; and how many more there are in all. */
export function grown(found, before, explained) {
  const blocks = Object.groupBy(found, copy => pair(copy.places.map(place => place.file)));
  const left = Object.entries(blocks).map(([files, list]) => [files, list.length - (explained[files] ?? 0)]);
  const now = Object.fromEntries(left.filter(([, count]) => count > 0).sort(([one], [other]) => (one < other ? -1 : 1)));
  const sum = counts => Object.values(counts).reduce((total, count) => total + count, 0);
  const added = Object.keys(now).filter(files => now[files] > (before[files] ?? 0));
  return { now, added: added.flatMap(files => blocks[files]), more: Math.max(0, sum(now) - sum(before)) };
}

async function main() {
  const explained = reasons(await readFile(path.join(repository, 'docs/development/copies.md'), 'utf8'));
  const before = JSON.parse(await readFile(baseline, 'utf8'));
  const report = [];
  const now = {};
  let more = 0;
  for (const name of Object.keys(scans)) {
    const found = await copies(repository, name);
    const growth = grown(found, before[name], explained);
    const [count, known] = [growth.now, before[name]].map(pairs => Object.values(pairs).reduce((sum, blocks) => sum + blocks, 0));
    now[name] = growth.now;
    more += growth.more;
    report.push(`${name}: ${count} copied blocks without a reason, ${known} in the baseline.`);
    if (growth.added.length) report.push('  These files share more than before:');
    for (const { places: [one, other], lines } of growth.added) report.push(`  ${one.file}:${one.lines} = ${other.file}:${other.lines} (${lines} lines)`);
    if (count < known) report.push('  Fewer than before. Lower the baseline: npm run check:copies -- --keep');
  }
  if (more) report.push(`${more} more than before. Give each behaviour one owner, or say in docs/development/copies.md why both are right.`);
  else if (process.argv.includes('--keep')) await writeFile(baseline, `${JSON.stringify(now, null, 2)}\n`);
  console.log(report.join('\n'));
  if (process.env.GITHUB_STEP_SUMMARY) await appendFile(process.env.GITHUB_STEP_SUMMARY, `### Copies\n\n\`\`\`\n${report.join('\n')}\n\`\`\`\n`);
  if (more) process.exitCode = 1;
}

if (import.meta.url === pathToFileURL(process.argv[1] ?? '').href) await main();
