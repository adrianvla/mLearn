import { createServer } from 'node:https';
import { once } from 'node:events';
import { readFile, writeFile, unlink } from 'node:fs/promises';
import { execFileSync } from 'node:child_process';
import { startCatalog } from '../../tools/catalog-server.mjs';

export async function certificates() {
  const openssl = process.platform === 'darwin'
    ? `${execFileSync('brew', ['--prefix', 'openssl@3'], { encoding: 'utf8' }).trim()}/bin/openssl`
    : 'openssl';
  const ssl = (...args) => execFileSync(openssl, args, { cwd: 'fixture', timeout: 15000 });
  const key = ['-newkey', 'rsa:2048', '-nodes'];
  ssl('req', '-x509', ...key, '-keyout', 'ca.key', '-out', 'ca.pem', '-days', '1',
    '-subj', '/CN=mLearn CI only', '-addext', 'basicConstraints=critical,CA:TRUE');
  try {
    ssl('req', '-new', ...key, '-keyout', 'server.key', '-out', 'server.csr', '-subj', '/CN=127.0.0.1');
    await writeFile('fixture/extensions', 'subjectAltName=IP:127.0.0.1\nextendedKeyUsage=serverAuth\n');
    ssl('x509', '-req', '-in', 'server.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key', '-set_serial', '1',
      '-days', '1', '-extfile', 'extensions', '-out', 'server.pem');
  } finally {
    await unlink('fixture/ca.key');
  }
}

export async function serve() {
  const files = await startCatalog('fixture/catalog', 0);
  const [handler] = files.listeners('request');
  files.close();
  const server = createServer({
    key: await readFile('fixture/server.key'), cert: await readFile('fixture/server.pem'),
  }, handler);
  server.listen(7780, '127.0.0.1');
  await once(server, 'listening');
  return server;
}

if (process.argv[2] === 'certificates') await certificates();
