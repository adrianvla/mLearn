import { spawnSync } from 'node:child_process';
import { mkdir, readFile, writeFile, stat, copyFile } from 'node:fs/promises';
import { createHash, createPrivateKey, createPublicKey, generateKeyPairSync, sign } from 'node:crypto';
import { fileURLToPath } from 'node:url';
import path from 'node:path';
import { existsSync, createReadStream } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const destination = path.join(root, 'target/plugin-cdn');
let plugins;
if (process.argv.includes('--sign-bundle')) {
  // Hosted native verification consumes the exact bundle built by the Rust
  // job. Only its disposable development key/expiry change on this host.
  plugins = JSON.parse(await readFile(path.join(destination, 'bundle.json'), 'utf8'));
} else {
const dataPrep=spawnSync('python3',['tools/prepare-wordnet.py','--offline'],{cwd:root,stdio:'inherit'});
if(dataPrep.status!==0) throw new Error('WordNet resource preparation failed');
const japanesePrep=spawnSync('python3',['tools/prepare-japanese.py','--offline'],{cwd:root,stdio:'inherit'});
if(japanesePrep.status!==0) throw new Error('Japanese pinned resource preparation failed');
const result = spawnSync('cargo', ['build', '-p', 'mlearn-example-hello', '-p', 'mlearn-example-tide', '-p', 'mlearn-example-standin', '-p','mlearn-language-english', '--target', 'wasm32-unknown-unknown', '--release'], { cwd: root, stdio: 'inherit' });
if (result.error || result.status !== 0) throw result.error ?? new Error('Plugin build failed');
const japaneseBuild = spawnSync('cargo', ['build', '--manifest-path','language-plugins/japanese/Cargo.toml','--locked','--target','wasm32-unknown-unknown','--release','--lib'], {cwd:root,stdio:'inherit'});
if (japaneseBuild.error || japaneseBuild.status !== 0) throw japaneseBuild.error ?? new Error('Japanese plugin build failed');
const target = process.env.CARGO_TARGET_DIR ? path.resolve(root,process.env.CARGO_TARGET_DIR) : path.join(root,'target');
const japaneseTarget = process.env.CARGO_TARGET_DIR ? target : path.join(root,'language-plugins/japanese/target');
// Its program is always built: the browser tests give it a small dictionary of their own.
const germanBuild = spawnSync('cargo', ['build', '--manifest-path', 'language-plugins/german/Cargo.toml', '--locked', '--target', 'wasm32-unknown-unknown', '--release', '--lib', '--target-dir', target], { cwd: root, stdio: 'inherit' });
if (germanBuild.error || germanBuild.status !== 0) throw germanBuild.error ?? new Error('German plugin build failed');
await mkdir(path.join(destination, 'modules'), { recursive: true });
await mkdir(path.join(destination, 'data'), { recursive: true });
const code = await readFile(path.join(target, 'wasm32-unknown-unknown/release/mlearn_example_hello.wasm'));
const data = await readFile(path.join(root, 'language-plugins/hello/assets/greeting.json'));
async function artifact(bytes, directory, extension) {
  const sha256 = createHash('sha256').update(bytes).digest('hex');
  const relative = `${directory}/${sha256}.${extension}`;
  await writeFile(path.join(destination, relative), bytes);
  return { path: relative, sha256, byteLength: bytes.length };
}
async function fileArtifact(source, directory, extension) {
  const hash=createHash('sha256');
  for await (const chunk of createReadStream(source)) hash.update(chunk);
  const sha256=hash.digest('hex');
  const relative=`${directory}/${sha256}.${extension}`;
  await copyFile(source,path.join(destination,relative));
  return {path:relative,sha256,byteLength:(await stat(source)).size};
}
/** German with its dictionary and its English pack, if they have been built here. Their sources are too large to fetch on the way. */
async function germanPackage() {
  const output = process.env.MLEARN_GERMAN_OUTPUT ?? path.join(root, '.mlearn/german-output');
  const files = { 'lexicon.sqlite': path.join(output, 'lexicon.sqlite'), 'meanings.sqlite': path.join(output, 'packs/de-en.sqlite') };
  const build = 'Build them with tools/prepare-german.py, as language-plugins/german/README.md says.';
  if (Object.values(files).some(file => !existsSync(file))) { console.log(`German is NOT in the list: its dictionary is not built. ${build}`); return null; }
  const db = new DatabaseSync(files['meanings.sqlite'], { readOnly: true });
  const { value } = db.prepare("SELECT value FROM resource_entries WHERE key='metadata'").get();
  db.close();
  const pack = JSON.parse(Buffer.from(value).toString('utf8'));
  if (pack.schemaVersion !== 2) { console.log(`German is NOT in the list: its packs have an older format. ${build}`); return null; }
  const german = JSON.parse(await readFile(path.join(root, 'language-plugins/german/plugin.json'), 'utf8'));
  const assets = {};
  for (const [name, file] of Object.entries(files)) assets[name] = await fileArtifact(file, 'data', 'sqlite');
  // A build that gave names which are not in the repository may not be what learners get: the next one could name things differently.
  const names = await Promise.all(['words.tsv.xz', `${pack.id.replace('org.mlearn.', '')}.tsv.xz`].map(async file => {
    const [given, kept] = [path.join(output, 'names', file), path.join(root, 'language-plugins/german/names', file)];
    return existsSync(given) && existsSync(kept) && (await readFile(given)).equals(await readFile(kept));
  }));
  console.log(`German is in the list, with ${pack.id} ${pack.version}.${names.every(Boolean) ? '' : ' NOT FOR A RELEASE: its names are not in language-plugins/german/names.'}`);
  return { ...german, resources: Object.fromEntries(Object.keys(files).map(name => [name, german.resources[name]])),
    code: await fileArtifact(path.join(target, 'wasm32-unknown-unknown/release/mlearn_german.wasm'), 'modules', 'wasm'), assets };
}
const base = JSON.parse(await readFile(path.join(root, 'language-plugins/hello/plugin.json'), 'utf8'));
const { fixture: _fixture, ...identity } = base;
const manifest = { ...identity, code: await artifact(code, 'modules', 'wasm'), assets: { 'greeting.json': await artifact(data, 'data', 'json') } };
const englishIdentity=JSON.parse(await readFile(path.join(root,'language-plugins/english/plugin.json'),'utf8'));
const english={...englishIdentity,resources:{'lexicon.sqlite':'key-value-sqlite-v1'},code:await fileArtifact(path.join(target,'wasm32-unknown-unknown/release/mlearn_language_english.wasm'),'modules','wasm'),assets:{'lexicon.sqlite':await fileArtifact(path.join(root,'target/wordnet/lexicon-v1.sqlite'),'data','sqlite')}};
const japaneseIdentity=JSON.parse(await readFile(path.join(root,'language-plugins/japanese/plugin.json'),'utf8'));
const japaneseFiles = {
  'sudachi.dic': await fileArtifact(path.join(root, 'target/japanese/system.dic'), 'data', 'dic'),
  'lexicon.sqlite': await fileArtifact(path.join(root, 'target/japanese/lexicon-v1.sqlite'), 'data', 'sqlite'),
  'meanings.sqlite': await fileArtifact(path.join(root, 'target/japanese/packs/ja-en.sqlite'), 'data', 'sqlite'),
};
// A package names exactly the resources it brings. The other places for packs stay empty.
const japanese = { ...japaneseIdentity, resources: Object.fromEntries(Object.keys(japaneseFiles).map(name => [name, japaneseIdentity.resources[name]])),
  code: await fileArtifact(path.join(japaneseTarget, 'wasm32-unknown-unknown/release/mlearn_japanese_engine.wasm'), 'modules', 'wasm'), assets: japaneseFiles };
const german = await germanPackage();
plugins = [manifest, english, japanese, ...german ? [german] : []];
}
const payload = Buffer.from(JSON.stringify({ schemaVersion: 1, expiresAt: Math.floor(Date.now() / 1000) + 172800, plugins }));
const privatePath = path.join(root, '.mlearn/dev-publisher.pem');
await mkdir(path.dirname(privatePath), { recursive: true });
if (!existsSync(privatePath)) {
  const { privateKey } = generateKeyPairSync('ed25519');
  await writeFile(privatePath, privateKey.export({ type: 'pkcs8', format: 'pem' }), { mode: 0o600 });
}
const privateKey = createPrivateKey(await readFile(privatePath));
const spki = createPublicKey(privateKey).export({ type: 'spki', format: 'der' });
const publicKey = spki.subarray(spki.length - 32).toString('base64');
await writeFile(path.join(destination, 'catalog.json'), JSON.stringify({ payload: payload.toString('base64'), signature: sign(null, payload, privateKey).toString('base64') }));
await writeFile(path.join(destination, 'bundle.json'), JSON.stringify(plugins));
await writeFile(path.join(root, '.mlearn/dev-trust.json'), JSON.stringify({ url: 'http://127.0.0.1:7780/catalog.json', publicKey }));
console.log(process.argv.includes('--sign-bundle')
  ? 'Signed the existing built plugin bundle for local native verification.'
  : 'Built hello, English and Japanese. Desktop authenticates/downloads code and data; mobile bundles executable plugins and resource inputs.');
