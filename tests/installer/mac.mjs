import assert from 'node:assert/strict';
import { execFileSync, spawn } from 'node:child_process';
import { once } from 'node:events';
import { copyFile, mkdir, rename, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { resolve } from 'node:path';
import { certificates, serve } from './https.mjs';

assert.equal(process.env.RUNNER_ENVIRONMENT, 'github-hosted');
const home = `${process.env.HOME}/Applications`;
const name = 'mLearn TEST ONLY.app';
const dest = `${home}/${name}`;
const mount = '/tmp/mlearn-school/disk';
const run = (tool, ...args) => execFileSync(tool, args, { encoding: 'utf8', timeout: 60000 }).trim();
async function pass(test, detail) {
  console.log(test, detail);
  await writeFile(`evidence/${test}.json`, JSON.stringify({ status: 'PASS', detail }));
}
async function install(version) {
  const file = resolve(`installers/mLearn-TEST-ONLY-${version}.dmg`);
  console.log(run('hdiutil', 'attach', file, '-readonly', '-nobrowse', '-mountpoint', mount));
  try {
    if (version === '3.0.1') await pass('mount', file);
    if (version === '3.0.2') await rename(dest, `${home}/previous.app`);
    run('ditto', `${mount}/${name}`, dest);
    const installed = run('plutil', '-extract', 'CFBundleShortVersionString', 'raw', `${dest}/Contents/Info.plist`);
    assert.equal(installed, version);
  } finally {
    run('hdiutil', 'detach', mount);
  }
}
let saved;
async function launch(stage, expected) {
  const server = createServer();
  server.listen(7781, '127.0.0.1');
  await once(server, 'listening');
  const signal = AbortSignal.timeout(95000);
  const receipt = once(server, 'request', { signal });
  const app = spawn('/usr/bin/open', ['-n', '-W', '--env', `SSL_CERT_FILE=${resolve('fixture/ca.pem')}`,
    '--stderr', resolve(`evidence/${stage}.log`), dest], { stdio: 'inherit' });
  const exit = once(app, 'exit');
  try {
    const [request, response] = await Promise.race([receipt, exit.then(([code]) => {
      throw new Error(`Launch ended before Reader: ${code}`);
    })]);
    response.writeHead(204).end();
    const value = decodeURIComponent(request.url.slice(1));
    run('screencapture', '-x', `evidence/${stage}.png`);
    // An error arrives as plain text.
    const found = value.startsWith('{') ? JSON.parse(value) : { state: value };
    assert.equal(found.state, expected);
    if (expected === 'saved') {
      saved = found.card;
      await writeFile('evidence/card.json', JSON.stringify(saved));
    } else {
      assert.deepEqual(found.card, saved);
    }
    const pid = run('pgrep', '-f', `^${dest}/Contents/MacOS/`);
    assert.match(pid, /^\d+$/);
    process.kill(Number(pid), 'SIGTERM');
    const [code] = await Promise.race([exit, once(signal, 'abort').then(() => {
      throw new Error('Application did not exit');
    })]);
    assert.equal(code, 0);
    await pass(stage, `${found.state} card ${found.card.id} "${found.card.meaning}", PID ${pid}`);
  } finally {
    server.close();
  }
}
await mkdir('evidence');
await mkdir(home, { recursive: true });
await mkdir('/tmp/mlearn-school');
await copyFile('tests/fixtures/reader/continuity.txt', '/tmp/mlearn-school/continuity.txt');
await certificates();
const catalog = await serve();
try {
  await install('3.0.1');
  await pass('install', `3.0.1 ${dest}`);
  await launch('read-save', 'saved');
  await launch('restart', 'reopened');
  await install('3.0.2');
  await launch('upgrade', 'reopened');
} catch (error) {
  await writeFile('evidence/failure.txt', String(error));
  run('screencapture', '-x', 'evidence/failure.png');
  throw error;
} finally {
  catalog.close();
}
