#!/usr/bin/env node
// Visual review server: shows golden/current or before/after screenshot pairs to the maintainer
// and stores their region annotations as .mlearn/review/<run>/feedback.json.
// Development tooling only. No dependencies. Usage:
//   node tools/review/serve.mjs .mlearn/review/<run> [--port 7790] [--hours 24] [--notify] [--detach]
import { createServer } from 'node:http';
import { readFile, writeFile, rename, stat } from 'node:fs/promises';
import { randomBytes, timingSafeEqual } from 'node:crypto';
import { networkInterfaces, hostname } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const index = args.indexOf(name);
  return index >= 0 && args[index + 1] ? args[index + 1] : fallback;
};
const runDir = args.find((a, i) => !a.startsWith('--') && !['--port', '--hours'].includes(args[i - 1]));
if (!runDir) {
  console.error('Usage: node tools/review/serve.mjs .mlearn/review/<run> [--port 7790] [--hours 24] [--notify]');
  process.exit(2);
}
const root = path.resolve(runDir);

// --detach: re-launch this server in its own session so the agent that started it
// can stop its own background jobs without taking the review link down with them.
if (args.includes('--detach')) {
  const { spawn } = await import('node:child_process');
  const { openSync } = await import('node:fs');
  const log = openSync(path.join(root, 'server.log'), 'a');
  const child = spawn(process.execPath, [fileURLToPath(import.meta.url), ...args.filter((a) => a !== '--detach')],
    { detached: true, stdio: ['ignore', log, log] });
  child.unref();
  console.log(`Review server detached (pid ${child.pid}); link and status in ${path.join(root, 'server.log')}`);
  process.exit(0);
}
const port = Number(option('--port', '7790'));
const hours = Number(option('--hours', '24'));
const page = path.join(path.dirname(fileURLToPath(import.meta.url)), 'index.html');
const feedbackFile = path.join(root, 'feedback.json');
const manifestFile = path.join(root, 'manifest.json');

const manifest = JSON.parse(await readFile(manifestFile, 'utf8'));
if (!Array.isArray(manifest.pairs) || manifest.pairs.length === 0) {
  console.error(`${manifestFile} has no pairs.`);
  process.exit(2);
}
// A pair compares a reference with a candidate. A golden is a maintainer-approved
// screenshot; a capture taken before a change is a "before" image, never a golden.
// Pairs use { golden, current } or { before, after } (or "kind": "before").
// The side keys are also the region "on" values written to feedback.json.
const SIDES = {
  golden: [{ key: 'golden', label: 'Golden', caption: 'Golden (target)' }, { key: 'current', label: 'Current', caption: 'Current app' }],
  before: [{ key: 'before', label: 'Before', caption: 'Before' }, { key: 'after', label: 'After', caption: 'After' }],
};
for (const pair of manifest.pairs) {
  const kind = pair.kind === 'before' || pair.before ? 'before' : 'golden';
  const [reference, candidate] = SIDES[kind];
  const files = kind === 'before'
    ? [pair.before ?? pair.golden, pair.after ?? pair.current]
    : [pair.golden, pair.current];
  if (!files[0] || !files[1]) {
    console.error(`Pair ${pair.id} needs ${reference.key} and ${candidate.key} images.`);
    process.exit(2);
  }
  for (const file of files) await stat(path.resolve(root, file));
  pair.kind = kind;
  pair.sides = { reference: { ...reference, src: files[0] }, candidate: { ...candidate, src: files[1] } };
}

const token = randomBytes(12).toString('base64url');
const tokenBytes = Buffer.from(token);
const authorized = (url) => {
  const given = Buffer.from(url.searchParams.get('t') ?? '');
  return given.length === tokenBytes.length && timingSafeEqual(given, tokenBytes);
};
const types = { '.png': 'image/png', '.jpg': 'image/jpeg', '.jpeg': 'image/jpeg', '.webp': 'image/webp' };

const send = (response, status, body, type = 'text/plain; charset=utf-8') => {
  response.writeHead(status, { 'Content-Type': type, 'Cache-Control': 'no-store' });
  response.end(body);
};

const readBody = (request, limit) => new Promise((resolve, reject) => {
  let size = 0;
  const chunks = [];
  request.on('data', (chunk) => {
    size += chunk.length;
    if (size > limit) { reject(new Error('too large')); request.destroy(); }
    else chunks.push(chunk);
  });
  request.on('end', () => resolve(Buffer.concat(chunks).toString('utf8')));
  request.on('error', reject);
});

const server = createServer(async (request, response) => {
  const url = new URL(request.url ?? '/', 'http://review');
  if (url.pathname === '/favicon.ico') { response.writeHead(204); return response.end(); }
  if (!authorized(url)) return send(response, 403, 'Missing or wrong review token.');
  try {
    if (request.method === 'GET' && url.pathname === '/') {
      return send(response, 200, await readFile(page), 'text/html; charset=utf-8');
    }
    if (request.method === 'GET' && url.pathname === '/manifest.json') {
      return send(response, 200, JSON.stringify(manifest), 'application/json');
    }
    if (request.method === 'GET' && url.pathname === '/feedback.json') {
      const body = await readFile(feedbackFile, 'utf8').catch(() => 'null');
      return send(response, 200, body, 'application/json');
    }
    if (request.method === 'GET' && url.pathname.startsWith('/img/')) {
      const target = path.resolve(root, decodeURIComponent(url.pathname.slice(5)));
      if (!target.startsWith(root + path.sep) || !types[path.extname(target).toLowerCase()]) {
        return send(response, 404, 'Not found');
      }
      return send(response, 200, await readFile(target), types[path.extname(target).toLowerCase()]);
    }
    if (request.method === 'POST' && url.pathname === '/feedback') {
      const feedback = JSON.parse(await readBody(request, 2_000_000));
      if (typeof feedback !== 'object' || feedback === null || Array.isArray(feedback)) throw new Error('bad feedback');
      feedback.run = manifest.run;
      feedback.savedAt = new Date().toISOString();
      const temporary = `${feedbackFile}.tmp`;
      await writeFile(temporary, JSON.stringify(feedback, null, 2));
      await rename(temporary, feedbackFile);
      if (feedback.status === 'submitted') console.log(`Review submitted: ${feedbackFile}`);
      return send(response, 200, JSON.stringify({ savedAt: feedback.savedAt }), 'application/json');
    }
    return send(response, 404, 'Not found');
  } catch (error) {
    return send(response, 400, 'Request failed.');
  }
});

// Prefer the Tailscale address (100.64.0.0/10) so the link works away from home.
const addresses = Object.values(networkInterfaces()).flat().filter((a) => a && a.family === 'IPv4' && !a.internal);
const tailscale = addresses.find((a) => {
  const [first, second] = a.address.split('.').map(Number);
  return first === 100 && second >= 64 && second <= 127;
});
const host = tailscale?.address ?? addresses[0]?.address ?? '127.0.0.1';
// Take the next free port if an older review is still running.
let chosen = port;
server.on('error', (error) => {
  if (error.code === 'EADDRINUSE' && chosen < port + 9) server.listen(++chosen, '0.0.0.0');
  else { console.error(error.message); process.exit(1); }
});
server.listen(chosen, '0.0.0.0');
server.on('listening', async () => {
  const link = `http://${host}:${chosen}/?t=${token}`;
  console.log(`Review ${manifest.run} (${manifest.pairs.length} pairs) on ${hostname()}`);
  console.log(link);
  if (!tailscale) console.log('No Tailscale address found; the link only works on this network.');
  if (args.includes('--notify')) {
    const topic = process.env.NTFY_TOPIC;
    if (!topic) console.log('NTFY_TOPIC is not set; no notification sent.');
    else {
      const questions = manifest.questions?.length ? `, ${manifest.questions.length} questions` : '';
      await fetch(`https://ntfy.sh/${topic}`, {
        method: 'POST',
        headers: { Title: `mLearn review: ${manifest.title ?? manifest.run}`, Priority: 'high', Click: link },
        body: `${manifest.pairs.length} screens to check${questions}. Tap to open.`,
      }).then((r) => console.log(r.ok ? 'Notification sent.' : `Notification failed: ${r.status}`),
        (e) => console.log(`Notification failed: ${e.message}`));
    }
  }
});

// The server is temporary: it stops by itself so nothing stays exposed.
setTimeout(() => { console.log('Review server stopped (time limit).'); process.exit(0); }, hours * 3_600_000).unref();
process.on('SIGINT', () => process.exit(0));
process.on('SIGTERM', () => process.exit(0));
