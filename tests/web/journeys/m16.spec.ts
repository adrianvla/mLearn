import { randomUUID } from 'node:crypto';
import { copyFile, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { crc32 } from 'node:zlib';
import type { Page } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../../apps/client/src/features/material/content';
import { test, expect, installPackage, toneWav } from './fixture';
import { closeInspector } from '../inspector-knowledge';

const PICTURE = path.join(process.cwd(), 'tests/fixtures/exchange/river.png');

/** A zip file of stored entries, the container of Anki packages and mLearn archives. */
function zip(entries: Record<string, Buffer>): Buffer {
  const files: Buffer[] = [];
  const directory: Buffer[] = [];
  let offset = 0;
  for (const [name, data] of Object.entries(entries)) {
    const common = Buffer.alloc(26);
    common.writeUInt16LE(20, 0);
    common.writeUInt32LE(crc32(data), 10);
    common.writeUInt32LE(data.length, 14);
    common.writeUInt32LE(data.length, 18);
    common.writeUInt16LE(Buffer.byteLength(name), 22);
    const file = Buffer.concat([Buffer.from('PK\x03\x04'), common, Buffer.from(name), data]);
    const place = Buffer.alloc(14);
    place.writeUInt32LE(offset, 10);
    directory.push(Buffer.concat([Buffer.from('PK\x01\x02'), Buffer.from([20, 0]), common, place, Buffer.from(name)]));
    files.push(file);
    offset += file.length;
  }
  const entriesOf = Buffer.concat(directory);
  const end = Buffer.alloc(22);
  end.write('PK\x05\x06');
  end.writeUInt16LE(directory.length, 8);
  end.writeUInt16LE(directory.length, 10);
  end.writeUInt32LE(entriesOf.length, 12);
  end.writeUInt32LE(offset, 16);
  return Buffer.concat([...files, entriesOf, end]);
}

/** Two notes as Anki exports them: one with a picture, a sound, a lost picture, an extra field and two reviews. */
async function ankiPackage(work: string, file: string) {
  const collection = path.join(work, 'collection.anki2');
  const db = new DatabaseSync(collection);
  db.exec(`CREATE TABLE col(models TEXT); CREATE TABLE notes(id INTEGER, guid TEXT, mid INTEGER, mod INTEGER, tags TEXT, flds TEXT);
    CREATE TABLE cards(id INTEGER, nid INTEGER, ord INTEGER); CREATE TABLE revlog(id INTEGER, cid INTEGER, ease INTEGER, ivl INTEGER, time INTEGER)`);
  db.prepare('INSERT INTO col VALUES(?)').run(JSON.stringify({ 1: { name: 'Basic',
    flds: ['Front', 'Back', 'Hint'].map((name, ord) => ({ name, ord })),
    tmpls: [{ name: 'Card 1', ord: 0, qfmt: '{{Front}}', afmt: '{{FrontSide}}<hr id=answer>{{Back}}' }] } }));
  const note = db.prepare('INSERT INTO notes VALUES(?,?,1,1700000500,?,?)');
  note.run(1700000000001, 'Gx1&river', ' nature ', ['river<img src="river.png"><img src="missing.png">[sound:walk.wav]',
    'a large natural stream of water', 'water'].join('\u001f'));
  note.run(1700000000002, 'Gx2&walk', '', ['walk home', 'go home on foot', ''].join('\u001f'));
  db.exec(`INSERT INTO cards VALUES(11,1700000000001,0),(12,1700000000002,0);
    INSERT INTO revlog VALUES(1700000100000,11,3,3,4000),(1700000200000,11,1,1,4000)`);
  db.close();
  await writeFile(file, zip({ 'collection.anki2': await readFile(collection),
    media: Buffer.from(JSON.stringify({ 0: 'river.png', 1: 'walk.wav' })), 0: await readFile(PICTURE), 1: toneWav(0.2, 0) }));
}

/** An mLearn archive with one item of a language package that is not installed. */
const foreignArchive = () => zip({ 'mlearn-exchange.json': Buffer.from(JSON.stringify({ format: 'mlearn-exchange', version: 1,
  items: [{ id: 'material-fluss', content: { ...emptyMaterial('org.example.german'), phrase: 'Fluss', meaning: 'river' },
    media: [], origins: [], reviews: [] }] })) });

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

// PLAN M16 Review: import an isolated copy, inspect retained material and review history, export and
// round-trip, rerun without duplication, and simulate a missing peer and a failed mapping.
// The imported file stays byte-identical.
test('M16 Anki package and archive exchange keeps identity, provenance and the source @settings @material @reader @inspector @m16', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(20_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-m16-'));
  const anki = await fakeAnki();
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  const all = () => client.materials({ after: null, query: '', sourceId: null, includeExcluded: true });
  try {
    const original = path.join(work, 'Vocabulary.apkg');
    const source = path.join(work, 'Vocabulary copy.apkg');
    await ankiPackage(work, original);
    await copyFile(original, source);
    const picks = { source, destination: path.join(work, 'mLearn.apkg') };
    await pickThrough(page, nativeCore.url, picks);
    await installPackage(page);

    // Inspect the copy: items, media and what will not be imported are shown before any write.
    await page.goto('/settings?section=import');
    const choose = page.getByRole('button', { name: 'Choose file to import', exact: true });
    await choose.click();
    const preview = page.getByTestId('exchange-preview');
    await expect(preview.getByText('Anki · 2 media files · 2 past reviews', { exact: true })).toBeVisible();
    await expect(preview.getByText('2 items', { exact: true })).toBeVisible();
    // What stays behind is one collapsed line; opened, it names each kind once.
    await preview.getByRole('button', { name: /^Not imported \(\d+\)$/ }).click();
    await expect(preview.getByText('Missing files: missing.png', { exact: true })).toBeVisible();
    expect((await all()).items).toHaveLength(0);

    // Import the notes into the installed English package.
    await preview.getByRole('button', { name: 'Import Items', exact: true }).click();
    await expect(preview.getByText('2 added · 0 already here · 2 past reviews kept', { exact: true })).toBeVisible({ timeout: 60_000 });
    await page.screenshot({ path: info.outputPath('m16-import.png') });

    // The retained Material keeps its media and shows where it came from.
    const river = (await all()).items.find(item => item.content.phrase === 'river');
    if (!river) throw new Error('The imported river note is missing');
    expect(river.content.meaning).toBe('a large natural stream of water');
    expect(river.media.map(media => media.mimeType).sort()).toEqual(['audio/wav', 'image/png']);
    await page.goto(`/materials?id=${encodeURIComponent(river.id)}`);
    const origins = page.getByTestId('material-origins');
    await expect(origins.getByText(/^From Anki, imported /)).toBeVisible();
    await expect(origins.getByText(/^2 past reviews there, last /)).toBeVisible();
    await expect(origins.getByText(/^Also kept: .*\bHint\b/)).toBeVisible();
    await expect(origins.getByText('Hint', { exact: true })).toHaveCount(0);
    await origins.getByRole('button', { name: 'Source field details', exact: true }).click();
    await expect(origins.getByText('Hint', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('m16-origins.png') });

    // The learner says something about the imported word where it is read.
    const text = path.join(work, 'Riverside.txt');
    await writeFile(text, 'The river carried a pebble.\n');
    const sourceText = await client.openDocument(text, 'org.mlearn.english');
    const inspector = page.getByTestId('inspector-panel');
    const word = page.getByTestId('reader-document-ready').getByRole('button', { name: /^river: /i });
    await page.goto(`/reader?id=${sourceText.source.id}`);
    await word.click();
    await inspector.getByRole('button', { name: 'Known', exact: true }).click();
    await expect(inspector.getByTestId('knowledge-state')).toHaveText('Known');
    await closeInspector(page);
    await expect(word).toHaveAccessibleName(/^river: known$/i);

    // Rerun the same import: nothing is duplicated, and what the learner said stays.
    await page.goto('/settings?section=import');
    await choose.click();
    await expect(preview.getByText('2 items, 2 items already imported', { exact: true })).toBeVisible();
    await preview.getByRole('button', { name: 'Import Items', exact: true }).click();
    await expect(preview.getByText('0 added · 2 already here', { exact: true })).toBeVisible({ timeout: 60_000 });
    await page.goto(`/reader?id=${sourceText.source.id}`);
    await expect(word).toHaveAccessibleName(/^river: known$/i);

    // Export as an Anki deck and import it back: the same items are recognized, not copied.
    await page.goto('/settings?section=import');
    await page.getByRole('button', { name: 'Anki deck', exact: true }).click();
    await page.getByRole('button', { name: 'Export Material', exact: true }).click();
    await expect(page.getByText('Exported 2 items, 2 media files and 2 past reviews.')).toBeVisible({ timeout: 60_000 });
    picks.source = picks.destination;
    await choose.click();
    await expect(preview.getByText(/^Anki · 2 media files\b/)).toBeVisible();
    await preview.getByRole('button', { name: 'Import Items', exact: true }).click();
    await expect(preview.getByText('0 added · 2 already here', { exact: true })).toBeVisible({ timeout: 60_000 });

    // The same round trip as an mLearn archive, whose items name their language package.
    picks.destination = path.join(work, 'mLearn Material.zip');
    await page.getByRole('button', { name: 'mLearn archive', exact: true }).click();
    await page.getByRole('button', { name: 'Export Material', exact: true }).click();
    await expect(page.getByText('Exported 2 items, 2 media files and 2 past reviews.')).toBeVisible({ timeout: 60_000 });
    picks.source = picks.destination;
    await choose.click();
    await expect(preview.getByText(/^mLearn archive · 2 media files\b/)).toBeVisible();
    await preview.getByRole('button', { name: /^Import English/ }).click();
    await expect(preview.getByText('0 added · 2 already here', { exact: true })).toBeVisible({ timeout: 60_000 });
    expect((await all()).items).toHaveLength(2);
    expect((await client.materialOrigins(river.id)).map(origin => origin.format)).toContain('anki');

    // Items of a language that is not installed are named and cannot be imported into another one by accident.
    picks.source = path.join(work, 'German.zip');
    await writeFile(picks.source, foreignArchive());
    await choose.click();
    await expect(preview.getByText('A language that isn’t installed', { exact: true })).toBeVisible();
    await expect(preview.getByRole('button', { name: 'Import A language that isn’t installed', exact: true })).toBeDisabled();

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
    expect((await all()).items).toHaveLength(3);
    await page.screenshot({ path: info.outputPath('m16-peer-missing.png') });

    expect((await readFile(source)).equals(await readFile(original))).toBe(true);
  } finally {
    await anki.close().catch(() => undefined);
    await rm(work, { recursive: true, force: true });
  }
});
