/// <reference types="node" />
import { test as base, expect, type Page } from '@playwright/test';
import { execFile } from 'node:child_process';
import { randomUUID } from 'node:crypto';
import { open, readFile, rm, stat } from 'node:fs/promises';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { createServer } from 'node:http';
import { promisify } from 'node:util';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../../tools/runtime-browser-qa.mjs';

export type NativeCore = Awaited<ReturnType<typeof startRuntimeBrowserQa>>;

/**
 * Milestone Review journeys: real Rust runtime, signed packages, SQLite and language execution behind
 * the browser-hosted UI. Every journey fails on any renderer console error or uncaught page error.
 * The QA transport answers native command errors with HTTP 500, which Chromium reports as a failed
 * resource load; in Tauri the same rejection is an IPC promise, so only that transport line is exempt.
 */
export const test = base.extend<{ nativeCore: NativeCore; consoleErrors: string[] }>({
  consoleErrors: async ({ page }, use) => {
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(`pageerror: ${error.message}`));
    page.on('console', message => {
      if (message.type() !== 'error') return;
      errors.push(`${message.text()} @ ${message.location().url}`);
    });
    await use(errors);
  },
  nativeCore: async ({ page, consoleErrors }, use, info) => {
    const native = await startRuntimeBrowserQa({ profile: `.mlearn/m01-m11/profiles/${info.title.slice(0, 24).replace(/\W+/g, '-')}-${randomUUID()}` });
    try {
      await attachNativeCore(page, native);
      await use(native);
      const transport = `${native.url}/invoke`;
      const product = consoleErrors.filter(line => !(line.startsWith('Failed to load resource') && line.endsWith(`@ ${transport}`)));
      await info.attach('console-errors.json', { body: JSON.stringify(consoleErrors, null, 2), contentType: 'application/json' });
      expect(product, 'renderer console errors').toEqual([]);
    } finally {
      // Route handlers still serving the page must finish before the runtime stops taking commands.
      await page.unrouteAll({ behavior: 'wait' });
      await native.close();
    }
    // A failed test keeps its profile for inspection; each one holds a 30 MB dictionary.
    if (info.status === info.expectedStatus) await rm(native.profile, { recursive: true, force: true });
  },
});

export { expect };

/** Connects a page to a runtime: native commands, source media and image pages, as the desktop host does. */
export async function attachNativeCore(page: Page, native: NativeCore) {
  await attachRuntimeBrowserQa(page, native.url);
  await page.route(`${native.url}/unsupported-media/**`, async route => {
    const id = decodeURIComponent(new URL(route.request().url()).pathname.split('/').pop() ?? '');
    let file: string;
    try { file = await native.invoke('source_media_path', { id }); } catch { await route.fulfill({ status: 404 }); return; }
    const { size } = await stat(file);
    const range = /bytes=(\d+)-(\d*)/.exec(route.request().headers().range ?? '');
    const start = range ? Number(range[1]) : 0;
    const end = Math.min(size - 1, range?.[2] ? Number(range[2]) : start + 4 * 1024 * 1024 - 1);
    const handle = await open(file, 'r');
    try {
      const body = Buffer.alloc(end - start + 1);
      await handle.read(body, 0, body.length, start);
      await route.fulfill({ status: 206, body, headers: {
        'Content-Type': mediaType(file), 'Accept-Ranges': 'bytes',
        'Content-Range': `bytes ${start}-${end}/${size}`, 'Content-Length': String(body.length),
      } });
    } finally { await handle.close(); }
  });
  // The desktop host turns a page's runtime location into displayable pixels; this harness
  // has no native media service, so it does the same from the location the runtime reports.
  await page.route(`${native.url}/invoke`, async route => {
    const body = route.request().postDataJSON();
    if (body?.command !== 'image_page_uri') { await route.fallback(); return; }
    let reply;
    try {
      reply = JSON.parse(await native.invoke('runtime_execute', { request: JSON.stringify({
        type: 'image_page_location', sourceId: body.args.sourceId, resourceId: body.args.resourceId,
      }) }));
    } catch (error) {
      // A runtime that cannot answer is a failed command for the app, as with the desktop host.
      await route.fulfill({ status: 500, json: { error: error instanceof Error ? error.message : 'Runtime unavailable' } });
      return;
    }
    if (reply.type !== 'image_page_location') {
      // Like the desktop host, a runtime rejection reaches the app as a failed command.
      console.warn('image_page_uri rejected', JSON.stringify(reply).slice(0, 200));
      await route.fulfill({ status: 500, json: { error: reply.message ?? 'Image page unavailable' } });
      return;
    }
    const location = reply.location;
    const bytes = await readFile(location.path);
    await route.fulfill({ json: { value: `data:${location.mimeType};base64,${bytes.toString('base64')}` } });
  });
}

/**
 * Moves everything the learner saw an hour and a bit into the past, and starts the runtime again.
 * Review does not ask what was in front of the learner a moment ago, such as a word just captured
 * or the other direction of a card. `last` is what the learner did last, which has to be saved first.
 */
export async function anHourLater(native: NativeCore, last: 'meeting/1' | 'answer/1' = 'meeting/1') {
  const db = new DatabaseSync(path.join(native.profile, 'profile.sqlite3'), { timeout: 5_000 });
  try {
    // What was on a page is saved when the learner leaves it.
    const saved = db.prepare(`SELECT count(*) AS count FROM event
      WHERE json_extract(body,'$.k')=? AND json_extract(body,'$.scaffolds[0].scaffold.kind') IS NOT 'solution'`);
    await expect.poll(() => saved.get(last)?.count).toBeGreaterThan(0);
    db.exec(`UPDATE event SET body=json_set(body,'$.stamp.t',json_extract(body,'$.stamp.t')-3700000)
        WHERE json_extract(body,'$.k')='meeting/1';
      UPDATE event SET body=json_set(body,'$.origin.t',json_extract(body,'$.origin.t')-3700000)
        WHERE json_extract(body,'$.k')='answer/1' AND json_extract(body,'$.origin.t') IS NOT NULL;
      UPDATE review_encounters SET asked_at=asked_at-3700,revealed_at=revealed_at-3700`);
  } finally { db.close(); }
  await native.crashRestart();
}

function mediaType(file: string) {
  const extension = path.extname(file).toLowerCase();
  return extension === '.webm' ? 'video/webm' : extension === '.mov' ? 'video/quicktime' : 'video/mp4';
}

export async function installPackage(page: Page, name: RegExp | string = /English/) {
  await page.goto('/settings?section=languages');
  await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
  const source = typeof name === 'string' ? name : name.source;
  const label = new RegExp(`^Install .*${source}`);
  // A package shows its installed mark once installed; Install is offered only before that.
  const installed = page.getByLabel(new RegExp(`^${source}.* installed$`)).first();
  await expect(installed.or(page.getByRole('button', { name: label })).first()).toBeVisible({ timeout: 30_000 });
  if (await installed.isVisible()) return;
  await page.getByRole('button', { name: label }).first().click();
  await expect(installed).toBeVisible({ timeout: 60_000 });
}

/** A generated one-minute VP8/Opus clip: playable in Playwright's Chromium, no private media. */
export async function createVideo(file: string, colour = 'navy', language?: string) {
  await promisify(execFile)('ffmpeg', ['-hide_banner', '-loglevel', 'error', '-y',
    '-f', 'lavfi', '-i', `color=c=${colour}:s=320x180:r=15:d=60`, '-f', 'lavfi', '-i', 'sine=frequency=440:sample_rate=48000:duration=60',
    '-c:v', 'libvpx', '-deadline', 'realtime', '-b:v', '150k', '-c:a', 'libopus', ...language ? ['-metadata:s:a:0', `language=${language}`] : [], '-shortest', file], { timeout: 90_000 });
}

/** A tone WAV: loud speech-like segment then silence, for synthesis and fake microphone input. */
export function toneWav(loudSeconds: number, silentSeconds: number, rate = 16000) {
  const samples = Math.round((loudSeconds + silentSeconds) * rate);
  const data = Buffer.alloc(samples * 2);
  for (let index = 0; index < samples; index++) {
    const loud = index < loudSeconds * rate;
    data.writeInt16LE(loud ? Math.round(12000 * Math.sin(2 * Math.PI * 220 * index / rate)) : 0, index * 2);
  }
  const header = Buffer.alloc(44);
  header.write('RIFF', 0); header.writeUInt32LE(36 + data.length, 4); header.write('WAVE', 8);
  header.write('fmt ', 12); header.writeUInt32LE(16, 16); header.writeUInt16LE(1, 20); header.writeUInt16LE(1, 22);
  header.writeUInt32LE(rate, 24); header.writeUInt32LE(rate * 2, 28); header.writeUInt16LE(2, 32); header.writeUInt16LE(16, 34);
  header.write('data', 36); header.writeUInt32LE(data.length, 40);
  return Buffer.concat([header, data]);
}

export type SpeechFixture = {
  readonly url: string;
  transcript: string;
  fail: boolean;
  readonly requests: { path: string; body: string }[];
  /** The audio of every utterance that came to be understood. */
  readonly recordings: Buffer[];
  close(): Promise<void>;
};

/** External OpenAI-compatible speech provider fixture; the runtime calls it natively. */
export async function startSpeechFixture(): Promise<SpeechFixture> {
  const requests: { path: string; body: string }[] = [];
  const recordings: Buffer[] = [];
  const state = { transcript: 'Hello there', fail: false };
  const server = createServer(async (request, response) => {
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    const body = Buffer.concat(chunks);
    requests.push({ path: request.url ?? '', body: request.url?.endsWith('/speech') ? body.toString() : `${body.length} bytes` });
    if (state.fail) { response.writeHead(503); response.end(); return; }
    if (request.url === '/v1/audio/speech') {
      // Longer than any other answer of the runtime may be.
      const audio = toneWav(16, 0);
      response.writeHead(200, { 'Content-Type': 'audio/wav', 'Content-Length': audio.length });
      response.end(audio);
    } else if (request.url === '/v1/audio/transcriptions') {
      const head = body.indexOf('\r\n\r\n', body.indexOf('filename=')) + 4;
      recordings.push(body.subarray(head, body.lastIndexOf('\r\n--')));
      response.writeHead(200, { 'Content-Type': 'application/json' });
      response.end(JSON.stringify({ text: state.transcript }));
    } else { response.writeHead(404); response.end(); }
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Speech fixture did not bind');
  return {
    url: `http://127.0.0.1:${address.port}/v1`, requests, recordings,
    get transcript() { return state.transcript; }, set transcript(value) { state.transcript = value; },
    get fail() { return state.fail; }, set fail(value) { state.fail = value; },
    close: () => new Promise<void>(resolve => { server.closeAllConnections(); server.close(() => resolve()); }),
  };
}

/** Developer mode is a persisted presentation preference; diagnostics journeys turn it on like a user would. */
export async function enableDeveloperMode(page: Page) {
  await page.addInitScript(() => localStorage.setItem('mlearn.developerMode', 'true'));
}

export async function execute<T = any>(native: NativeCore, request: object): Promise<T> {
  return JSON.parse(await native.invoke('runtime_execute', { request: JSON.stringify(request) }));
}
