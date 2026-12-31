import { createHash, generateKeyPairSync, sign } from 'node:crypto';
import { createReadStream } from 'node:fs';
import { copyFile, mkdir, readFile, stat, writeFile } from 'node:fs/promises';

await mkdir('fixture/catalog', { recursive: true });
async function artifact(source, suffix) {
  const hash = createHash('sha256');
  for await (const chunk of createReadStream(source)) hash.update(chunk);
  const sha256 = hash.digest('hex');
  const path = `${sha256}.${suffix}`;
  await copyFile(source, `fixture/catalog/${path}`);
  return { path, sha256, byteLength: (await stat(source)).size };
}
const english = {
  ...JSON.parse(await readFile('language-plugins/english/plugin.json', 'utf8')),
  resources: { 'lexicon.sqlite': 'key-value-sqlite-v1' },
  code: await artifact('target/wasm32-unknown-unknown/release/mlearn_language_english.wasm', 'wasm'),
  assets: { 'lexicon.sqlite': await artifact('target/wordnet/lexicon-v1.sqlite', 'sqlite') },
};
const payload = Buffer.from(JSON.stringify({
  schemaVersion: 1, expiresAt: Math.floor(Date.now() / 1000) + 172800, plugins: [english],
}));
// The private half never leaves this process.
const pair = generateKeyPairSync('ed25519');
const publicKey = pair.publicKey.export({ type: 'spki', format: 'der' }).subarray(-32).toString('base64');
await writeFile('fixture/catalog/catalog.json', JSON.stringify({
  payload: payload.toString('base64'), signature: sign(null, payload, pair.privateKey).toString('base64'),
}));
await writeFile('fixture/trust.json', JSON.stringify({ url: 'https://127.0.0.1:7780/catalog.json', publicKey }));
