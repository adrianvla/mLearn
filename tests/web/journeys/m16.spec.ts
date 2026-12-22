import { randomUUID, createHash } from 'node:crypto';
import { cp, mkdtemp, readdir, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './fixture';
import { openKnowledge } from '../inspector-knowledge';

const FIXTURE = path.join(process.cwd(), 'tests/fixtures/exchange/v2-profile');

async function digest(root: string): Promise<string> {
  const hash = createHash('sha256');
  const walk = async (directory: string): Promise<string[]> => (await Promise.all((await readdir(directory, { withFileTypes: true }))
    .map(entry => entry.isDirectory() ? walk(path.join(directory, entry.name)) : [path.join(directory, entry.name)]))).flat();
  for (const file of (await walk(root)).sort()) { hash.update(path.relative(root, file)); hash.update(await readFile(file)); }
  return hash.digest('hex');
}

/** A local AnkiConnect stand-in: one deck with a mapped note, a note type without the phrase field, and review history. */
async function fakeAnki() {
  const added: Record<string, unknown>[] = [];
  const notes = [
    { noteId: 1700000000101, modelName: 'Basic', tags: ['anki'], mod: 1700000500, cards: [17001],
      fields: { Front: { value: 'shore', order: 0 }, Back: { value: 'the land along a river', order: 1 } } },
    { noteId: 1700000000102, modelName: 'Cloze', tags: [], mod: 1700000500, cards: [17002],
      fields: { Text: { value: 'The {{c1::river}} is wide.', order: 0 } } },
  ];
  const results: Record<string, (params: any) => unknown> = {
    version: () => 6, deckNames: () => ['Default', 'Vocabulary'], modelNames: () => ['Basic', 'Cloze'],
    findNotes: () => notes.map(note => note.noteId),
    notesInfo: params => notes.filter(note => params.notes.includes(note.noteId)),
    getReviewsOfCards: () => ({ 17001: [{ id: 1700000100000, ease: 3, ivl: 4, time: 5200, type: 1 }] }),
    retrieveMediaFile: () => false,
    addNote: params => { added.push(params.note.fields); return 1800000000000 + added.length; },
  };
  const server: Server = createServer(async (request, response) => {
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    const body = JSON.parse(Buffer.concat(chunks).toString());
    const answer = results[body.action];
    response.writeHead(200, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify(answer ? { result: answer(body.params), error: null } : { result: null, error: 'unsupported action' }));
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Fake AnkiConnect did not bind');
  return { url: `http://127.0.0.1:${address.port}`, added,
    close: () => new Promise<void>(resolve => { server.closeAllConnections(); server.close(() => resolve()); }) };
}

async function pickThrough(page: Page, url: string, picks: { source: string; destination: string }) {
  await page.route(`${url}/invoke`, async route => {
    const body = route.request().postDataJSON();
    if (body?.command === 'pick_exchange_source') await route.fulfill({ json: { value: picks.source } });
    else if (body?.command === 'pick_exchange_destination') await route.fulfill({ json: { value: picks.destination } });
    else await route.fallback();
  });
}

// PLAN M16 Review: import an isolated copy, inspect retained material and evidence, export and
// round-trip, rerun without duplication, and simulate a missing peer and a failed mapping.
// The original profile copy stays byte-identical.
test('M16 legacy and Anki exchange keeps identity, provenance and the source @settings @material @reader @inspector @m16', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(20_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-m16-'));
  const anki = await fakeAnki();
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    const source = path.join(work, 'v2 profile copy');
    await cp(FIXTURE, source, { recursive: true });
    const before = await digest(source);
    const picks = { source, destination: path.join(work, 'mLearn.apkg') };
    await pickThrough(page, nativeCore.url, picks);
    await installPackage(page);

    // Inspect the copy: groups, media and what will not be imported are shown before any write.
    await page.goto('/settings?section=import');
    await page.getByRole('button', { name: 'Choose profile folder', exact: true }).click();
    const preview = page.getByTestId('exchange-preview');
    await expect(preview.getByText(/^mLearn 2 profile · 2 media files\b/)).toBeVisible();
    await expect(preview.getByText('2 items and 9 words', { exact: true })).toBeVisible();
    // What stays behind is one collapsed line; opened, it names each kind once.
    await preview.getByRole('button', { name: /^Not imported \(\d+\)$/ }).click();
    await expect(preview.getByText('Missing files: missing.png', { exact: true })).toBeVisible();
    await expect(preview.getByText(/^Kept, not used: .*\bsettings\b/)).toBeVisible();
    await expect(preview.getByText(/^Kept, not used: .*\bschedule\b/)).toBeVisible();
    expect((await client.materials({ after: null, query: '', sourceId: null, includeExcluded: true })).items).toHaveLength(0);

    // Import the English group into the installed English package.
    await preview.getByRole('button', { name: 'Import English', exact: true }).click();
    await expect(preview.getByText('2 added · 0 already here · 2 past reviews kept · 9 words recorded', { exact: true })).toBeVisible({ timeout: 60_000 });
    await expect(preview.getByText('German', { exact: true })).toBeVisible();
    await expect(preview.getByRole('button', { name: 'Import German', exact: true })).toBeDisabled();
    await page.screenshot({ path: info.outputPath('m16-import.png') });

    // The retained Material keeps its media and shows where it came from.
    const river = (await client.materials({ after: null, query: 'river', sourceId: null, includeExcluded: true })).items
      .find(item => item.content.phrase === 'river');
    if (!river) throw new Error('The imported river card is missing');
    expect(river.media.map(media => media.mimeType)).toEqual(['image/png', 'audio/wav']);
    await page.goto(`/materials?id=${encodeURIComponent(river.id)}`);
    const origins = page.getByTestId('material-origins');
    await expect(origins.getByText(/^From mLearn 2 profile, imported /)).toBeVisible();
    await expect(origins.getByText(/^2 past reviews there, last /)).toBeVisible();
    // Kept v2 fields read by their grouped names; the raw field names stay behind Details.
    await expect(origins.getByText(/^Also kept: .*\bschedule\b/)).toBeVisible();
    await expect(origins.getByText(/^Also kept: .*\bdates\b/)).toBeVisible();
    await expect(origins.getByText(/(^|, )ease(,|$)/)).toHaveCount(0);
    await origins.getByRole('button', { name: 'Source field details', exact: true }).click();
    await expect(origins.getByText(/(^|, )ease(,|$)/)).toBeVisible();
    await page.screenshot({ path: info.outputPath('m16-origins.png') });

    // Inspect real annotated content: a unique claim and a separate inference retain their v2 basis.
    const text = path.join(work, 'Riverside.txt');
    await writeFile(text, 'The river carried a pebble.\n');
    const sourceText = await client.openDocument(text, 'org.mlearn.english');
    await page.goto(`/reader?id=${sourceText.source.id}`);
    const inspector = page.getByTestId('inspector-panel');
    const document = page.getByTestId('reader-document-ready');
    await document.getByRole('button', { name: /^river: /i }).click();
    await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Knowledge: Known', exact: true })).toBeVisible();
    await openKnowledge(inspector);
    await expect(inspector.getByText(/^mLearn 2 profile: marked known/)).toBeVisible();
    await page.screenshot({ path: info.outputPath('m16-knowledge.png') });
    await page.reload();
    await document.getByRole('button', { name: /^pebble: /i }).click();
    await openKnowledge(inspector);
    await expect(inspector.getByText(/^mLearn 2 profile: inferred learning/)).toBeVisible();

    // Rerun the same import: nothing is duplicated.
    await page.goto('/settings?section=import');
    await page.getByRole('button', { name: 'Choose profile folder', exact: true }).click();
    await expect(preview.getByText('2 items and 9 words, 2 items already imported', { exact: true })).toBeVisible();
    await preview.getByRole('button', { name: 'Import English', exact: true }).click();
    await expect(preview.getByText('0 added · 2 already here · 9 words already recorded', { exact: true })).toBeVisible({ timeout: 60_000 });

    // Export as an Anki deck and import it back: the same items are recognized, not copied.
    await page.getByRole('button', { name: 'Anki deck', exact: true }).click();
    await page.getByRole('button', { name: 'Export Material', exact: true }).click();
    await expect(page.getByText('Exported 2 items, 2 media files and 2 past reviews.')).toBeVisible({ timeout: 60_000 });
    picks.source = picks.destination;
    await page.getByRole('button', { name: 'Choose file to import', exact: true }).click();
    await expect(preview.getByText(/^Anki · 2 media files\b/)).toBeVisible();
    await preview.getByRole('button', { name: 'Import Items', exact: true }).click();
    await expect(preview.getByText('0 added · 2 already here')).toBeVisible({ timeout: 60_000 });
    const linked = await client.materialOrigins(river.id);
    expect(linked.map((origin: { format: string }) => origin.format).sort()).toEqual(['anki', 'mlearn_v2']);

    // Connect a live Anki peer, get its deck (one note type cannot be mapped) and send Material.
    await page.getByLabel('AnkiConnect address', { exact: true }).fill(anki.url);
    await page.getByLabel('Deck', { exact: true }).fill('Vocabulary');
    await page.getByRole('button', { name: 'Save Anki settings', exact: true }).click();
    // The state is shown beside the check, never as the check button itself.
    await expect(page.getByTestId('anki-status')).toHaveText('Connected');
    await page.getByRole('button', { name: 'Get notes', exact: true }).click();
    await expect(page.getByText(/^2 of 2 notes · 1 added · 0 already here · 1 past reviews kept$/)).toBeVisible({ timeout: 60_000 });
    await page.getByRole('button', { name: 'Details (1)', exact: true }).click();
    await expect(page.getByText('No phrase field: Cloze', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Send to Anki', exact: true }).click();
    await expect(page.getByText('2 sent', { exact: true })).toBeVisible({ timeout: 60_000 });
    expect(anki.added.map(fields => (fields as { Front: string }).Front).sort()).toEqual(['river', 'walk home']);
    await page.getByRole('button', { name: 'Get notes', exact: true }).click();
    await expect(page.getByText(/^2 of 2 notes · 0 added · 1 already here$/)).toBeVisible({ timeout: 60_000 });
    await page.screenshot({ path: info.outputPath('m16-anki.png') });

    // The peer goes away: local Material and links stay, and the state says so in place.
    await anki.close();
    await page.getByRole('button', { name: 'Check connection', exact: true }).click();
    // Why, and what stays usable, is visible without hover (touch has none), with the recovery beside it.
    const status = page.getByTestId('anki-status');
    await expect(status).toContainText('Anki isn’t reachable. Open Anki with AnkiConnect, then check again.');
    await expect(status).toContainText('3 items stay available here while Anki is closed.');
    await expect(status.getByRole('button', { name: 'Check again', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Check connection', exact: true })).toHaveCount(0);
    expect((await client.materials({ after: null, query: '', sourceId: null, includeExcluded: true })).items).toHaveLength(3);
    await page.screenshot({ path: info.outputPath('m16-peer-missing.png') });

    expect(await digest(source)).toBe(before);
  } finally {
    await anki.close().catch(() => undefined);
    await rm(work, { recursive: true, force: true });
  }
});
