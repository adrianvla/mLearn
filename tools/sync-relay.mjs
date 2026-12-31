// Self-hostable mailbox relay for mLearn device sync: JSON lines over TCP.
// It stores sealed blobs per mailbox for a bounded time and never reads them: mailbox
// identifiers and blob keys derive from a pairing secret only the two devices hold.
// Protocol and operation: docs/implementation/SYNC-RELAY.md.
//   node tools/sync-relay.mjs [--port 7792] [--host 127.0.0.1] [--dir <folder>]
import { createServer } from 'node:net';
import { mkdirSync, readdirSync, readFileSync, renameSync, rmSync, writeFileSync } from 'node:fs';
import path from 'node:path';

const LINE_BYTES = 512 * 1024;
const BLOB_CHARS = 400 * 1024;
const BLOBS_PER_BOX = 256;
const BOXES = 10_000;
const TAKE = 16;
const TTL_MS = 14 * 24 * 60 * 60 * 1000;
const MESSAGES_PER_SECOND = 100;

const mailbox = value => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
const base64 = value => typeof value === 'string' && value.length > 0 && value.length <= BLOB_CHARS && /^[A-Za-z0-9+/]+={0,2}$/.test(value);

export async function startSyncRelay({ port = 0, host = '127.0.0.1', dir = null, capacity = BLOBS_PER_BOX } = {}) {
  /** @type {Map<string, {next: number, items: {seq: number, blob: string, at: number}[]}>} */
  const boxes = new Map();
  const sockets = new Set();
  if (dir) {
    mkdirSync(dir, { recursive: true });
    for (const name of readdirSync(dir)) {
      if (!name.endsWith('.json') || !mailbox(name.slice(0, -5))) continue;
      try { boxes.set(name.slice(0, -5), JSON.parse(readFileSync(path.join(dir, name), 'utf8'))); }
      catch { rmSync(path.join(dir, name), { force: true }); }
    }
  }
  const persist = id => {
    if (!dir) return;
    const file = path.join(dir, `${id}.json`);
    const box = boxes.get(id);
    if (!box || !box.items.length) { rmSync(file, { force: true }); return; }
    writeFileSync(`${file}.tmp`, JSON.stringify(box));
    renameSync(`${file}.tmp`, file);
  };
  const expire = id => {
    const box = boxes.get(id);
    if (!box) return;
    const kept = box.items.filter(item => Date.now() - item.at < TTL_MS);
    if (kept.length !== box.items.length) { box.items = kept; persist(id); }
    if (!box.items.length) boxes.delete(id);
  };
  const write = (socket, message) => { if (!socket.destroyed) socket.write(`${JSON.stringify(message)}\n`); };

  function handle(socket, message) {
    if (!mailbox(message?.box)) return write(socket, { type: 'error', code: 'invalid' });
    const id = message.box;
    expire(id);
    switch (message.type) {
      case 'put': {
        if (!base64(message.blob)) return write(socket, { type: 'error', code: 'invalid' });
        if (!boxes.has(id) && boxes.size >= BOXES) return write(socket, { type: 'error', code: 'full' });
        const box = boxes.get(id) ?? { next: 1, items: [] };
        if (box.items.length >= capacity) return write(socket, { type: 'error', code: 'full' });
        box.items.push({ seq: box.next++, blob: message.blob, at: Date.now() });
        boxes.set(id, box);
        persist(id);
        return write(socket, { type: 'stored' });
      }
      case 'take': {
        // A reply is one line of at most LINE_BYTES, which always fits the first blob.
        const items = [];
        let size = 0;
        for (const { seq, blob } of (boxes.get(id)?.items ?? []).slice(0, TAKE)) {
          size += blob.length + 64;
          if (items.length && size > LINE_BYTES - 1024) break;
          items.push({ seq, blob });
        }
        return write(socket, { type: 'blobs', items });
      }
      // How many blobs wait. Their sender learns from it whether they were taken or have expired.
      case 'held': return write(socket, { type: 'held', count: boxes.get(id)?.items.length ?? 0 });
      case 'ack': {
        if (!Number.isSafeInteger(message.through) || message.through < 1) return write(socket, { type: 'error', code: 'invalid' });
        const box = boxes.get(id);
        if (box) { box.items = box.items.filter(item => item.seq > message.through); persist(id); }
        return write(socket, { type: 'acked' });
      }
      default:
        return write(socket, { type: 'error', code: 'invalid' });
    }
  }

  const server = createServer(socket => {
    sockets.add(socket);
    let buffered = '';
    let window = { start: performance.now(), count: 0 };
    socket.setTimeout(60_000, () => socket.destroy());
    socket.on('data', chunk => {
      buffered += chunk.toString('utf8');
      if (buffered.length > LINE_BYTES && !buffered.includes('\n')) { socket.destroy(); return; }
      let newline;
      while ((newline = buffered.indexOf('\n')) >= 0) {
        const line = buffered.slice(0, newline);
        buffered = buffered.slice(newline + 1);
        if (performance.now() - window.start >= 1000) window = { start: performance.now(), count: 0 };
        if (++window.count > MESSAGES_PER_SECOND) { write(socket, { type: 'error', code: 'rate_limited' }); continue; }
        let message;
        try { message = JSON.parse(line); } catch { write(socket, { type: 'error', code: 'invalid' }); continue; }
        handle(socket, message);
      }
    });
    socket.on('error', () => {});
    socket.on('close', () => sockets.delete(socket));
  });
  await new Promise((resolve, reject) => { server.once('error', reject); server.listen(port, host, resolve); });
  const address = server.address();
  return {
    port: address.port,
    address: `${host}:${address.port}`,
    mailboxes: () => [...boxes.entries()].map(([id, box]) => ({ id, blobs: box.items.length })),
    async close() {
      for (const socket of sockets) socket.destroy();
      await new Promise(resolve => server.close(() => resolve()));
    },
  };
}

// Playwright loads this file through its CommonJS transform, so the script entry avoids
// import.meta and top-level await.
if (process.argv[1]?.endsWith('sync-relay.mjs')) {
  const option = (name, fallback) => {
    const index = process.argv.indexOf(name);
    return index > 0 ? process.argv[index + 1] : fallback;
  };
  startSyncRelay({ port: Number(option('--port', 7792)), host: option('--host', '127.0.0.1'), dir: option('--dir', null) })
    .then(relay => console.log(`mLearn sync relay on ${relay.address}`))
    .catch(error => { console.error(error); process.exitCode = 1; });
}
