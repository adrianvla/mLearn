import { createHash, createPrivateKey, sign } from 'node:crypto';
// UI acceptance adapter: real Rust/SQLite/language execution; only the external
// text provider/catalog availability is controlled. Native window/media/clipboard claims require
// the separate consuming-platform harness and are never fabricated here.
import { spawn } from 'node:child_process';
import { createServer } from 'node:http';
import { appendFile, cp, readFile, mkdir, rm, writeFile } from 'node:fs/promises';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createInterface } from 'node:readline';
import { EventEmitter, once } from 'node:events';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { startCatalog } from './catalog-server.mjs';

/** The entries of a dictionary as the file that a language package reads. */
function keyValueFile(entries) {
  const folder = mkdtempSync(path.join(tmpdir(), 'mlearn-dictionary-')), file = path.join(folder, 'entries.sqlite');
  try {
    const db = new DatabaseSync(file);
    db.exec('CREATE TABLE resource_entries(key TEXT PRIMARY KEY, value BLOB NOT NULL) WITHOUT ROWID');
    const add = db.prepare('INSERT INTO resource_entries VALUES(?,?)');
    for (const [key, value] of Object.entries(entries)) add.run(key, Buffer.from(typeof value === 'string' ? value : JSON.stringify(value)));
    db.close();
    return readFileSync(file);
  } finally { rmSync(folder, { recursive: true, force: true }); }
}

async function closeServer(server) {
  server.closeAllConnections();
  await new Promise((resolve, reject) => server.close(error => error ? reject(error) : resolve()));
}

function nativeHost(binary, profile, trust) {
  // Plugin metrics let journeys count language-pipeline initializations; other diagnostics pass through.
  const child = spawn(binary, [profile, JSON.stringify(trust)], {
    stdio: ['pipe', 'pipe', 'pipe'], env: { ...process.env, MLEARN_PLUGIN_METRICS: '1' },
  });
  // Language capability calls (not guest start-up) by capability id, for this runtime process.
  /** @type {Record<string, number>} */
  const calls = {};
  const diagnostics = createInterface({ input: child.stderr });
  diagnostics.on('line', line => {
    if (line.startsWith('plugin-work ')) {
      const [, capability] = line.match(/ capability="([^"]*)"/) ?? [];
      if (capability && !line.includes(' phase=initialize ')) calls[capability] = (calls[capability] ?? 0) + 1;
      return;
    }
    if (/^(plugin-slot|plugin-initialize-memory|plugin-memory|runtime-work) /.test(line)) return;
    process.stderr.write(`${line}\n`);
  });
  const pending = new Map();
  let next = 0;
  let readyResolve, readyReject;
  const ready = new Promise((resolve, reject) => { readyResolve = resolve; readyReject = reject; });
  const timer = setTimeout(() => readyReject(new Error('Native QA owner did not become ready')), 15000);
  // Set once the runtime stops accepting commands (stdin ended or process gone); later commands reject with it.
  let closed = null;
  child.once('exit', (code, signal) => { closed ??= new Error(`Native QA owner exited (${code ?? signal})`); });
  const exit = new Promise(resolve => child.once('close', (code, signal) => {
    clearTimeout(timer);
    const error = closed ?? new Error(`Native QA owner exited (${code ?? signal})`);
    readyReject(error);
    for (const waiter of pending.values()) waiter.reject(error);
    pending.clear();
    resolve({ code, signal });
  }));
  child.once('error', error => { clearTimeout(timer); readyReject(error); });
  child.stdin.on('error', error => {
    for (const waiter of pending.values()) waiter.reject(error);
    pending.clear();
  });
  const lines = createInterface({ input: child.stdout });
  lines.on('line', line => {
    let response;
    try {
      if (line.length > 4_194_304) throw new Error('Native QA reply exceeded its bound');
      response = JSON.parse(line);
    } catch (error) {
      readyReject(error);
      for (const waiter of pending.values()) waiter.reject(error);
      pending.clear();
      child.kill('SIGTERM');
      return;
    }
    if (response.event === 'ready') { clearTimeout(timer); readyResolve(); return; }
    const waiter = pending.get(response.id);
    if (!waiter) {
      child.kill('SIGTERM');
      return;
    }
    pending.delete(response.id);
    if (Object.hasOwn(response, 'error')) {
      if (typeof response.error === 'string') waiter.reject(new Error(response.error));
      else if (response.error && typeof response.error === 'object' && response.error.type === 'error')
        waiter.reject(response.error);
      else waiter.reject(new Error('Malformed native QA error'));
    } else waiter.resolve(response.value);
  });
  return {
    child, ready,
    /** Language capability calls made by this runtime process, by capability id. */
    get calls() { return { ...calls }; },
    invoke(command, args) {
      const lane = ['begin_bounded_read', 'begin_review_validation'].includes(command) ? 'operation_begin'
        : ['cancel_bounded_read', 'cancel_review_validation'].includes(command) ? 'operation_cancel'
        : command === 'cancel_source_open' ? command : 'ordinary';
      const limit = lane === 'ordinary' ? 32 : lane === 'cancel_source_open' ? 1 : 2;
      if (closed || !child.stdin.writable) return Promise.reject(closed ?? new Error('Native QA owner stdin is closed'));
      if ([...pending.values()].filter(waiter => waiter.lane === lane).length >= limit)
        return Promise.reject({ type: 'error', code: 'busy', failure: { kind: 'busy' } });
      const id = ++next;
      return new Promise((resolve, reject) => {
        pending.set(id, { resolve, reject, lane });
        child.stdin.write(`${JSON.stringify({ id, command, request: args?.request ?? null,
          read_id: args?.id ?? null })}\n`, error => {
          if (error) { pending.delete(id); reject(error); }
        });
      });
    },
    async stop(crash = false) {
      closed ??= new Error('Native QA owner was stopped');
      if (crash) child.kill('SIGKILL');
      else child.stdin.end();
      let forced = false;
      const timeout = setTimeout(() => { forced = true; child.kill('SIGKILL'); }, 15000);
      const result = await exit;
      clearTimeout(timeout);
      lines.close(); diagnostics.close();
      if (forced) throw new Error('The core did not end within 15 s after its input was closed, and was killed');
      if (!crash && result.code !== 0) throw new Error(`The core ended with ${result.code ?? result.signal} after its input was closed`);
    },
  };
}

const templates = new Map();
/**
 * A profile prepared once per test process (packages installed, catalogs built) and copied
 * into each test's own profile through `template`; tests never share a profile.
 */
export function preparedProfile(name, prepare, binary) {
  if (!templates.has(name)) templates.set(name, (async () => {
    const directory = path.resolve('.mlearn/web-profile-templates', `${process.pid}-${name}`);
    await rm(directory, { recursive: true, force: true });
    process.once('exit', () => rmSync(directory, { recursive: true, force: true }));
    const native = await startRuntimeBrowserQa({ profile: directory, ...(binary ? { binary } : {}) });
    try { await prepare(native); } finally { await native.close(); }
    return directory;
  })());
  return templates.get(name);
}

export async function startRuntimeBrowserQa({ profile, template = null, binary = 'target/debug/examples/runtime_browser_qa',
  responseText = 'Children walked home.' }) {
  const trust = JSON.parse(await readFile('.mlearn/dev-trust.json', 'utf8'));
  if (template) await cp(await template, profile, { recursive: true, errorOnExist: true, force: false });
  await mkdir(profile, { recursive: true });
  let catalogMode = 'complete', heldCatalog = null, release = null, standIns = [];
  const catalogEvents = new EventEmitter();
  const catalog = await startCatalog(path.resolve('target/plugin-cdn'), 0, async (request, response, byteLength) => {
    if ((release || standIns.length) && request.url?.endsWith('catalog.json') && catalogMode !== 'fail') {
      // A newer release of the same artifacts, or a stand-in beside them, signed with the development key the profile trusts.
      const envelope = JSON.parse(await readFile(path.resolve('target/plugin-cdn/catalog.json'), 'utf8'));
      const payload = JSON.parse(Buffer.from(envelope.payload, 'base64'));
      for (const manifest of payload.plugins) if (manifest.id === release?.packageId) manifest.version = release.version;
      // The small German of the tests takes the place of the whole one, if that has been built here.
      payload.plugins = [...payload.plugins.filter(({ id }) => !standIns.some(offered => offered.id === id)), ...standIns];
      const bytes = Buffer.from(JSON.stringify(payload));
      const key = createPrivateKey(await readFile('.mlearn/dev-publisher.pem'));
      const body = JSON.stringify({ payload: bytes.toString('base64'), signature: sign(null, bytes, key).toString('base64') });
      response.writeHead(200, { 'Content-Type': 'application/json', 'Content-Length': Buffer.byteLength(body) });
      response.end(body);
      return;
    }
    if (catalogMode === 'fail') {
      response.writeHead(503);
      response.end();
    } else if (catalogMode === 'hold' && !request.url?.endsWith('.json')) {
      if (heldCatalog) throw new Error('Only one catalog response may remain active');
      heldCatalog = response;
      const closed = new Promise(resolve => response.once('close', resolve));
      response.writeHead(200, { 'Content-Type': 'application/octet-stream', 'Content-Length': byteLength });
      response.flushHeaders();
      catalogEvents.emit('started');
      await closed;
      heldCatalog = null;
      catalogEvents.emit('closed');
    }
  });
  trust.url = `http://127.0.0.1:${catalog.address().port}/catalog.json`;
  // With MLEARN_TEST_TIMING=<file>, each runtime appends its start and package-install time on close.
  const timing = { startMs: 0, installMs: 0, catalogMs: 0 };
  const started = async host => {
    const begin = performance.now();
    try { await host.ready; } finally { timing.startMs += performance.now() - begin; }
  };
  const invoke = async (command, args) => {
    const request = command === 'runtime_execute' ? args?.request ?? '' : '';
    const phase = /"type":"(available_packages|install_package)"/.test(request) ? 'installMs'
      : /"type":"(prepare_collection|collection_preparation_status)"/.test(request) ? 'catalogMs' : null;
    const begin = performance.now();
    try { return await core.invoke(command, args); } finally { if (phase) timing[phase] += performance.now() - begin; }
  };
  let core = nativeHost(path.resolve(binary), path.resolve(profile), trust);
  try { await started(core); } catch (error) {
    await core.stop().catch(stopError => console.error(stopError));
    await closeServer(catalog);
    throw error;
  }
  let mode = 'complete', held = null, providerRequests = 0;
  const providerEvents = new EventEmitter();
  const counts = new Map();
  /** The file the next native picker hands over, and the picked files the app has let go of. */
  let nextPick = null;
  const releasedPicks = [];
  // The desktop host's part of authored media: the runtime names the file, the host reads its bytes.
  let writingFont = { state: 'by_language' };
  const hostMedia = {
    // The desktop host asks the fonts of its system; here the browser finds them by the language.
    async writing_font() { return writingFont; },
    async authored_media_uri({ id }) {
      const reply = JSON.parse(await invoke('runtime_execute', { request: JSON.stringify({ type: 'material_media', id }) }));
      if (reply.type !== 'material_media') throw new Error(reply.message ?? 'Authored media is unavailable');
      return `data:${reply.location.media.mimeType};base64,${await readFile(reply.location.path, 'base64')}`;
    },
    async pick_authored_media({ kind }) {
      const file = nextPick;
      nextPick = null;
      return file && { path: file, name: path.basename(file), kind };
    },
    async release_media_capture({ path: file }) { releasedPicks.push(file); return null; },
  };
  const allowed = new Set(['http://127.0.0.1:4173', 'http://localhost:4173']);
  const server = createServer(async (request, response) => {
    const origin = request.headers.origin;
    if (origin && !allowed.has(origin)) { response.writeHead(403); response.end(); return; }
    if (origin) response.setHeader('Access-Control-Allow-Origin', origin);
    response.setHeader('Access-Control-Allow-Headers', 'content-type');
    if (request.method === 'OPTIONS') { response.writeHead(204); response.end(); return; }
    try {
      let body = '', size = 0;
      for await (const chunk of request) {
        size += chunk.length;
        // The runtime checks what each kind of request may be; the longest carries a recording.
        if (size > 3 * 1024 * 1024) throw new Error('QA transport request exceeds its bound');
        body += chunk;
      }
      const value = JSON.parse(body);
      if (request.url === '/invoke') {
        if (typeof value.command !== 'string') throw new Error('Missing native command');
        if (value.command === 'runtime_execute' || value.command === 'execute_bounded_read') {
          const command = JSON.parse(value.args.request);
          const key = command.type === 'conversation' ? `conversation:${command.command.action}` : command.type;
          counts.set(key, (counts.get(key) ?? 0) + 1);
        } else if (['begin_bounded_read', 'cancel_bounded_read', 'cancel_source_open'].includes(value.command)) {
          counts.set(value.command, (counts.get(value.command) ?? 0) + 1);
        }
        const result = Object.hasOwn(hostMedia, value.command)
          ? await hostMedia[value.command](value.args) : await invoke(value.command, value.args);
        if (!response.destroyed) {
          response.writeHead(200, { 'Content-Type': 'application/json' });
          response.end(JSON.stringify({ value: result }));
        }
      } else if (request.url === '/v1/chat/completions') {
        providerRequests++;
        if (mode === 'fail') {
          response.writeHead(503, { 'Content-Type': 'application/json' });
          response.end(JSON.stringify({ error: 'The external provider fixture is unavailable' }));
          return;
        }
        response.writeHead(200, { 'Content-Type': 'text/event-stream', 'Cache-Control': 'no-cache' });
        response.write(`data: ${JSON.stringify({ choices: [{ index: 0, delta: { content: responseText }, finish_reason: null }] })}\n\n`);
        if (mode === 'hold') {
          if (held) throw new Error('Only one provider response may remain active');
          held = response;
          response.once('close', () => {
            if (held === response) held = null;
            providerEvents.emit('closed', providerRequests);
          });
          providerEvents.emit('started', providerRequests);
        } else {
          response.end(`data: ${JSON.stringify({ choices: [{ index: 0, delta: {}, finish_reason: 'stop' }] })}\n\ndata: [DONE]\n\n`);
        }
      } else { response.writeHead(404); response.end(); }
    } catch (error) {
      if (!response.destroyed) {
        response.writeHead(500, { 'Content-Type': 'application/json' });
        const told = error && typeof error === 'object' && error.type === 'error';
        response.end(JSON.stringify({ error: told ? error
          : error instanceof Error ? error.message : String(error) }));
      }
    }
  });
  try {
    await new Promise((resolve, reject) => { server.once('error', reject); server.listen(0, '127.0.0.1', resolve); });
  } catch (error) { await core.stop(); await closeServer(catalog); throw error; }
  const url = `http://127.0.0.1:${server.address().port}`;
  /** Puts a package that no catalog on disk names beside the real ones. */
  const offer = async (manifest, module, assets, extension = 'json') => {
    const directory = path.resolve('target/plugin-cdn');
    const artifact = async (bytes, folder, extension) => {
      const sha256 = createHash('sha256').update(bytes).digest('hex');
      const relative = `${folder}/${sha256}.${extension}`;
      await writeFile(path.join(directory, relative), bytes);
      return { path: relative, sha256, byteLength: bytes.length };
    };
    const files = await Promise.all(Object.entries(assets).map(async ([name, text]) => [name, await artifact(Buffer.from(text), 'data', extension)]));
    standIns.push({ ...manifest, code: await artifact(await readFile(`target/wasm32-unknown-unknown/release/${module}.wasm`), 'modules', 'wasm'),
      assets: Object.fromEntries(files) });
  };
  return {
    url, profile, catalogUrl: trust.url,
    get pid() { return core.child.pid; },
    invoke,
    providerMode(value) {
      if (!['complete', 'hold', 'fail'].includes(value)) throw new Error('Unknown external provider fixture mode');
      mode = value;
    },
    /** What the external provider fixture answers from now on. */
    providerText(value) { responseText = value; },
    catalogRelease(packageId, version) { release = { packageId, version }; },
    /** What the host answers when it is asked for the font of a writing. */
    setWritingFont(font) { writingFont = font; },
    /** Offers an invented language beside the real packages: `language` is the asset of language-plugins/standin. */
    offerStandIn: language => offer({ id: language.package, displayName: language.label, version: '1', abiVersion: 9,
      // A package names a writing and its sample letters together, or neither.
      ...(language.writing ? { writing: language.writing, letters: [...new Set(language.words.flatMap(([word]) => [...word]))].join('') } : {}),
      capabilities: ['describe', 'links', 'read', 'ask', 'check', 'sample', 'match', 'typed'] }, 'mlearn_example_standin', { 'language.json': JSON.stringify(language) }),
    /** Offers language-plugins/tide, a sign language without a script, a sound or a word. */
    offerTide: () => offer({ id: 'example.tide', displayName: 'Tide', version: '1', abiVersion: 9,
      capabilities: ['describe', 'links', 'read', 'ask', 'check'] }, 'mlearn_example_tide', {}),
    /** Offers language-plugins/german itself with the small dictionary of its own tests. `packs`: which of its packs are chosen
     * as the first, the second and a school's, by their names in tests/packs.json. */
    offerGerman: async packs => {
      const read = async file => JSON.parse(await readFile(path.join('language-plugins/german', file), 'utf8'));
      const [identity, words, small] = await Promise.all(['plugin.json', 'tests/fixture.json', 'tests/packs.json'].map(read));
      const chosen = ['meanings.sqlite', 'meanings-2.sqlite', 'school.sqlite'].flatMap((file, at) => packs[at] ? [[file, small[packs[at]]]] : []);
      const assets = Object.fromEntries([['lexicon.sqlite', words], ...chosen].map(([file, entries]) => [file, keyValueFile(entries)]));
      // A package names exactly the resources it brings.
      const resources = Object.fromEntries(Object.keys(assets).map(file => [file, identity.resources[file]]));
      await offer({ ...identity, resources }, 'mlearn_german', assets, 'sqlite');
    },
    pickNext(file) { nextPick = path.resolve(file); },
    releasedPicks,
    pluginCalls: () => core.calls,
    catalogMode(value) {
      if (!['complete', 'hold', 'fail'].includes(value)) throw new Error('Unknown catalog fixture mode');
      catalogMode = value;
    },
    nextCatalogStart: () => once(catalogEvents, 'started', { signal: AbortSignal.timeout(5000) }),
    nextCatalogClose: () => once(catalogEvents, 'closed', { signal: AbortSignal.timeout(5000) }),
    metadata: () => ({ providerRequests, activeProvider: held !== null, activeCatalog: heldCatalog !== null,
      counts: Object.fromEntries(counts) }),
    nextProviderStart: () => once(providerEvents, 'started', { signal: AbortSignal.timeout(5000) }),
    nextProviderClose: () => once(providerEvents, 'closed', { signal: AbortSignal.timeout(5000) }),
    releaseProvider() {
      if (!held) throw new Error('No actual provider request is held');
      const response = held; held = null;
      response.end(`data: ${JSON.stringify({ choices: [{ index: 0, delta: {}, finish_reason: 'stop' }] })}\n\ndata: [DONE]\n\n`);
    },
    async crashRestart() {
      await core.stop(true);
      core = nativeHost(path.resolve(binary), path.resolve(profile), trust);
      await started(core);
    },
    async close() {
      try { await core.stop(); }
      finally {
        await closeServer(server); await closeServer(catalog);
        if (process.env.MLEARN_TEST_TIMING) await appendFile(process.env.MLEARN_TEST_TIMING,
          `${JSON.stringify({ profile, closedAt: Date.now(), ...timing })}\n`);
      }
    },
  };
}

export async function attachRuntimeBrowserQa(page, url) {
  await page.addInitScript(({ url }) => {
    Object.defineProperty(globalThis, 'isTauri', { value: true });
    Object.defineProperty(window, '__MLEARN_MEDIA_BASE__', { value: `${url}/unsupported-media/` });
    let nextCallback = 0;
    Object.defineProperty(window, '__TAURI_INTERNALS__', {
      configurable: false,
      value: {
        metadata: { currentWindow: { label: 'qa-browser' }, currentWebview: { label: 'qa-browser' } },
        transformCallback(callback, once = false) {
          const id = ++nextCallback;
          window[`_${id}`] = data => { if (once) delete window[`_${id}`]; callback(data); };
          return id;
        },
        unregisterCallback(id) { delete window[`_${id}`]; },
        async invoke(command, args) {
          const response = await fetch(`${url}/invoke`, {
            method: 'POST', headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify({ command, args }),
          });
          const result = await response.json();
          if (!response.ok || Object.hasOwn(result, 'error')) {
            if (command === 'capture_external' && result.error && typeof result.error === 'object')
              throw result.error;
            if (result.error && typeof result.error === 'object' && result.error.type === 'error')
              throw result.error;
            throw new Error(result.error ?? 'Native QA transport failed');
          }
          return result.value;
        },
      },
    });
  }, { url });
}
