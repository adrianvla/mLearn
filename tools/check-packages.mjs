// Builds and tests every Rust package outside the root workspace. They are found
// among the tracked manifests, so that none can be left out unnoticed.
import { execFileSync, spawnSync } from 'node:child_process';
import { readFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const has = (text, table) => new RegExp(`^\\s*\\[\\s*${table}\\s*[.\\]]`, 'm').test(text);

// `manifests` are { path, text }; `members` are the manifest paths that some workspace covers.
export function classify(manifests, members) {
  return {
    separate: manifests.filter(m => m.path !== 'Cargo.toml' && has(m.text, 'workspace')).map(m => m.path),
    uncovered: manifests.filter(m => has(m.text, 'package') && !members.includes(m.path)).map(m => m.path),
  };
}

const commands = manifest => [
  ['test', '--locked', '--manifest-path', manifest],
  ...(manifest.startsWith('language-plugins/')
    ? [['build', '--locked', '--release', '--lib', '--target', 'wasm32-unknown-unknown', '--manifest-path', manifest]]
    : []),
];

function main(list) {
  const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
  const output = (command, args) => execFileSync(command, args, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 26 });
  const manifests = output('git', ['ls-files', '-z', '--', 'Cargo.toml', '*/Cargo.toml']).split('\0').filter(Boolean)
    .map(file => ({ path: file, text: readFileSync(path.join(root, file), 'utf8') }));
  const { separate } = classify(manifests, []);
  const members = ['Cargo.toml', ...separate].flatMap(workspace =>
    JSON.parse(output('cargo', ['metadata', '--no-deps', '--format-version', '1', '--manifest-path', workspace]))
      .packages.map(p => path.relative(root, p.manifest_path).split(path.sep).join('/')));
  const { uncovered } = classify(manifests, members);

  const results = separate.map(manifest => {
    if (list) {
      for (const args of commands(manifest)) console.log(`cargo ${args.join(' ')}`);
      return { manifest, failed: [] };
    }
    const failed = commands(manifest)
      .filter(args => spawnSync('cargo', args, { cwd: root, stdio: 'inherit' }).status !== 0)
      .map(args => args[0]);
    return { manifest, failed };
  });

  if (!list) {
    for (const { manifest, failed } of results) {
      console.log(`${manifest}: ${failed.length ? `FAILED (cargo ${failed.join(', cargo ')})` : 'ok'}`);
    }
  }
  for (const manifest of uncovered) console.error(`${manifest}: ERROR, no workspace covers this package`);
  if (uncovered.length || results.some(result => result.failed.length)) process.exitCode = 1;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  main(process.argv.includes('--list'));
}
