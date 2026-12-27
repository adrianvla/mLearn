import { execFileSync } from 'node:child_process';
import { appendFile, mkdir, readFile, readdir, rename, stat, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { readCard } from './reader.mjs';

const mac = process.platform === 'darwin';
if (process.env.RUNNER_ENVIRONMENT !== 'github-hosted') throw new Error('Hosted CI only');
// Enable the test CA in this disposable checkout only. Keep HTTPS and signed catalog checks.
await appendFile('apps/desktop/src-tauri/Cargo.toml', `
[dependencies.reqwest]
version = "=0.12.28"
default-features = false
features = ["rustls-tls-native-roots"]
`);
const kind = mac ? 'dmg' : 'nsis';
const ext = mac ? 'dmg' : 'exe';
process.env.MLEARN_RELEASE_CATALOG_TRUST = await readFile('fixture/trust.json', 'utf8');
await mkdir('installers');
if (mac) {
  // WKWebView has no Tauri WebDriver. Bundle only a fixed test, no command listener.
  const index = 'apps/client/dist/index.html';
  const html = await readFile(index, 'utf8');
  if (!html.includes('</body>')) throw new Error('Missing export body');
  await writeFile(index, html.replace('</body>', '<script src="/school.js"></script></body>'));
  await writeFile('apps/client/dist/school.js', `
    function report(value) {
      const img = new Image();
      img.src = 'http://127.0.0.1:7781/' + encodeURIComponent(value);
    }
    (${readCard})('/tmp/mlearn-school/continuity.txt').then(found => report(JSON.stringify(found)), error => report(String(error)));
  `);
}
for (const version of ['3.0.1', '3.0.2']) {
  const config = {
    version, productName: 'mLearn TEST ONLY', identifier: 'net.kikan.mlearn.installertest',
    build: { beforeBuildCommand: '' },
  };
  const file = resolve('target/school.json');
  await writeFile(file, JSON.stringify(config));
  execFileSync(process.execPath, [resolve('node_modules/@tauri-apps/cli/tauri.js'),
    'build', '--ci', '--bundles', kind, '--config', file], { cwd: 'apps/desktop', stdio: 'inherit' });
  const dir = `target/release/bundle/${kind}`;
  const files = (await readdir(dir)).filter(name => name.endsWith(`.${ext}`) && name.includes(version));
  if (files.length !== 1) throw new Error(`Expected one ${version} installer: ${files}`);
  const dest = `installers/mLearn-TEST-ONLY-${version}.${ext}`;
  await rename(`${dir}/${files[0]}`, dest);
  console.log(dest, (await stat(dest)).size, 'bytes');
}
