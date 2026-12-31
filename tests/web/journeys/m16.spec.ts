import { randomUUID } from 'node:crypto';
import { copyFile, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../../apps/client/src/features/material/content';
import { test, expect, installPackage, toneWav } from './fixture';
import { closeInspector } from '../inspector-knowledge';
import { fakeAnki, pickThrough, setUp, zip } from './anki';

const PICTURE = path.join(process.cwd(), 'tests/fixtures/exchange/river.png');

/** Two notes as Anki exports them: one with a picture, a sound, a lost picture, an extra field and two reviews. */
async function ankiPackage(work: string, file: string) {
  const collection = path.join(work, 'collection.anki2');
  const db = new DatabaseSync(collection);
  db.exec(`CREATE TABLE col(models TEXT, decks TEXT); CREATE TABLE notes(id INTEGER, guid TEXT, mid INTEGER, mod INTEGER, tags TEXT, flds TEXT);
    CREATE TABLE cards(id INTEGER, nid INTEGER, ord INTEGER, did INTEGER, odid INTEGER); CREATE TABLE revlog(id INTEGER, cid INTEGER, ease INTEGER, ivl INTEGER, time INTEGER)`);
  db.prepare('INSERT INTO col VALUES(?,?)').run(JSON.stringify({ 1: { name: 'Basic',
    flds: ['Front', 'Back', 'Hint'].map((name, ord) => ({ name, ord })),
    tmpls: [{ name: 'Card 1', ord: 0, qfmt: '{{Front}}', afmt: '{{FrontSide}}<hr id=answer>{{Back}}' }] } }), JSON.stringify({ 1: { name: 'Default' } }));
  const note = db.prepare('INSERT INTO notes VALUES(?,?,1,1700000500,?,?)');
  note.run(1700000000001, 'Gx1&river', ' nature ', ['river<img src="river.png"><img src="missing.png">[sound:walk.wav]',
    'a large natural stream of water', 'water'].join('\u001f'));
  note.run(1700000000002, 'Gx2&walk', '', ['walk home', 'go home on foot', ''].join('\u001f'));
  db.exec(`INSERT INTO cards VALUES(11,1700000000001,0,1,0),(12,1700000000002,0,1,0);
    INSERT INTO revlog VALUES(1700000100000,11,3,3,4000),(1700000200000,11,1,1,4000)`);
  db.close();
  await writeFile(file, zip({ 'collection.anki2': await readFile(collection),
    media: Buffer.from(JSON.stringify({ 0: 'river.png', 1: 'walk.wav' })), 0: await readFile(PICTURE), 1: toneWav(0.2, 0) }));
}

/** An mLearn archive with one item of a language package that is not installed. */
const foreignArchive = () => zip({ 'mlearn-exchange.json': Buffer.from(JSON.stringify({ format: 'mlearn-exchange', version: 1,
  items: [{ id: 'material-fluss', content: { ...emptyMaterial('org.example.german'), phrase: 'Fluss', meaning: 'river' },
    media: [], origins: [], reviews: [] }] })) });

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
    const types = preview.getByTestId('anki-note-type');
    await expect(types).toHaveCount(1);
    await expect(types).toContainText('2 notes');
    // Two notes are too few to be sure, so mLearn asks instead of guessing.
    await expect(types.getByTestId('anki-note-type-state')).toHaveText('Check this');
    // Without a language there is nothing to confirm, and the reason stands beside the button.
    await expect(types.getByRole('combobox', { name: /^Language of/ })).toHaveText('Choose a language');
    await expect(types.getByRole('button', { name: /is right$/ })).toBeDisabled();
    await expect(types.getByText('Choose a language first.', { exact: true })).toBeVisible();
    // What stays behind is one collapsed line; opened, it names each kind once.
    await preview.getByRole('button', { name: /^Not imported \(\d+\)$/ }).click();
    await expect(preview.getByText('Missing files: missing.png', { exact: true })).toBeVisible();
    expect((await all()).items).toHaveLength(0);

    // Say what the fields are, and import the notes.
    await setUp(page, preview, 'Basic', 'English', { Front: 'Word', Back: 'Meaning' });
    await preview.getByRole('button', { name: 'Import 2 notes', exact: true }).click();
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
    // The setup is remembered.
    await expect(types.getByTestId('anki-note-type-state')).toHaveText('Ready');
    await preview.getByRole('button', { name: 'Import 2 notes', exact: true }).click();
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
    await preview.getByRole('button', { name: 'Import 2 notes', exact: true }).click();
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

    // Connect a live Anki peer, get its notes (one note type is left out) and send Material.
    await page.getByLabel('AnkiConnect address', { exact: true }).fill(anki.url);
    await page.getByRole('button', { name: 'Save Anki settings', exact: true }).click();
    // The state is shown beside the check, never as the check button itself.
    await expect(page.getByTestId('anki-status')).toHaveText('Connected');
    const pick = async (label: string, value: string) => {
      await page.getByRole('combobox', { name: new RegExp(`^${label}`) }).click();
      await page.getByRole('option', { name: value, exact: true }).click();
    };
    await pick('Send to deck', 'Vocabulary');
    await pick('Send as note type', 'Basic');
    await page.getByRole('button', { name: 'Save Anki settings', exact: true }).click();
    const get = page.getByRole('button', { name: 'Get notes', exact: true });
    const live = page.getByTestId('anki-note-types').last();
    await expect(get).toBeEnabled();
    await get.click();
    // The file was about another deck, so this one is asked about, with what was said there filled in.
    const basic = live.getByTestId('anki-note-type').filter({ hasText: 'Basic' });
    await expect(basic.getByTestId('anki-note-type-state')).toHaveText('Check this');
    await expect(basic.getByRole('combobox', { name: /^Language of/ })).toHaveText('English');
    await expect(basic.getByRole('combobox', { name: /^Front is/ })).toHaveText('Word');
    await basic.getByRole('button', { name: /is right$/ }).click();
    await expect(basic.getByTestId('anki-note-type-state')).toHaveText('Ready');
    const cloze = live.getByTestId('anki-note-type').filter({ hasText: 'Cloze' });
    await expect(cloze.getByTestId('anki-note-type-state')).toHaveText('Check this');
    await cloze.getByRole('button', { name: /^Leave out/ }).click();
    await expect(cloze.getByTestId('anki-note-type-state')).toHaveText('Left out');
    await live.getByRole('button', { name: 'Import 1 note', exact: true }).click();
    await expect(live.getByText('1 added · 0 already here · 1 past reviews kept', { exact: true })).toBeVisible({ timeout: 60_000 });
    // Only what was made here is sent. What came from Anki would be there twice.
    await client.createMaterial(client.prepareMaterial({ ...emptyMaterial('org.mlearn.english'), phrase: 'pebble', meaning: 'a small round stone' }));
    await page.getByRole('button', { name: 'Send to Anki', exact: true }).click();
    await expect(page.getByText('1 sent', { exact: true })).toBeVisible({ timeout: 60_000 });
    expect(anki.added.map(fields => (fields as { Front: string }).Front)).toEqual(['pebble']);
    await get.click();
    await live.getByRole('button', { name: 'Import 1 note', exact: true }).click();
    await expect(live.getByText('0 added · 1 already here', { exact: true })).toBeVisible({ timeout: 60_000 });
    await page.screenshot({ path: info.outputPath('m16-anki.png') });

    // The peer goes away: local Material and links stay, and the state says so in place.
    await anki.close();
    await page.getByRole('button', { name: 'Check connection', exact: true }).click();
    // Why, and what stays usable, is visible without hover (touch has none), with the recovery beside it.
    const status = page.getByTestId('anki-status');
    await expect(status).toContainText('Anki isn’t reachable. Open Anki with AnkiConnect, then check again.');
    await expect(status).toContainText('4 items stay available here while Anki is closed.');
    await expect(status.getByRole('button', { name: 'Check again', exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Check connection', exact: true })).toHaveCount(0);
    expect((await all()).items).toHaveLength(4);
    await page.screenshot({ path: info.outputPath('m16-peer-missing.png') });

    expect((await readFile(source)).equals(await readFile(original))).toBe(true);
  } finally {
    await anki.close().catch(() => undefined);
    await rm(work, { recursive: true, force: true });
  }
});

test('M16 a change of a note type that is not saved says so where it was made, and Retry makes it @settings @m16', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(20_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-m16-unsaved-'));
  try {
    const picks = { source: path.join(work, 'Vocabulary.apkg'), destination: path.join(work, 'unused.zip') };
    await ankiPackage(work, picks.source);
    await installPackage(page);
    await pickThrough(page, nativeCore.url, picks);
    let failing = '';
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const text = route.request().postDataJSON()?.args?.request;
      if (failing && typeof text === 'string' && JSON.parse(text).command?.action === failing)
        await route.fulfill({ json: { value: JSON.stringify({ type: 'error', code: 'operation', message: 'disk I/O error' }) } });
      else await route.fallback();
    });
    await page.goto('/settings?section=import');
    await page.getByRole('button', { name: 'Choose file to import', exact: true }).click();
    const type = page.getByTestId('exchange-preview').getByTestId('anki-note-type');
    const alert = type.getByRole('alert'), retry = type.getByRole('button', { name: 'Retry', exact: true });
    const near = async (control: import('@playwright/test').Locator) => {
      const [pressed, said] = await Promise.all([control.boundingBox(), alert.boundingBox()]);
      return said!.y - pressed!.y - pressed!.height;
    };
    failing = 'set_up_anki';
    const leaveOut = type.getByRole('button', { name: /^Leave out/ });
    await leaveOut.click();
    await expect(alert).toHaveCount(1);
    expect(await near(leaveOut)).toBeLessThan(48);
    await expect(alert).toBeInViewport({ ratio: 1 });
    failing = '';
    await retry.click();
    await expect(type.getByTestId('anki-note-type-state')).toHaveText('Left out');
    await expect(alert).toHaveCount(0);
    await type.getByRole('button', { name: /^Include/ }).click();
    await expect(type.getByTestId('anki-note-type-state')).toHaveText('Check this');

    // A field says it in its own row.
    failing = 'set_up_anki';
    const back = type.getByRole('combobox', { name: /^Back is/ });
    await back.click();
    await page.getByRole('option', { name: 'Sentence', exact: true }).click();
    await expect(alert).toHaveCount(1);
    expect(await near(back)).toBeLessThan(48);
    failing = '';
    await retry.click();
    await expect(back).toHaveText('Sentence');
    await expect(alert).toHaveCount(0);
  } finally { await rm(work, { recursive: true, force: true }); }
});

// The languages come with the answer to `snapshot`. Requests wait for each other, so a slow answer also delays
// the file. A failed one does not: the file is read, and the languages arrive when Settings are loaded again.
test('M16 a chosen file follows languages that arrive late @settings @m16', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(20_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-m16-late-'));
  try {
    const picks = { source: path.join(work, 'Words.zip'), destination: path.join(work, 'unused.zip') };
    await writeFile(picks.source, zip({ 'mlearn-exchange.json': Buffer.from(JSON.stringify({ format: 'mlearn-exchange', version: 1,
      items: [{ id: 'material-brook', content: { ...emptyMaterial('org.mlearn.english'), phrase: 'brook', meaning: 'a small stream' },
        media: [], origins: [], reviews: [] }] })) }));
    await installPackage(page);
    await pickThrough(page, nativeCore.url, picks);
    let answers = false;
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const body = route.request().postDataJSON();
      const request = typeof body?.args?.request === 'string' ? JSON.parse(body.args.request) : body?.args?.request;
      if (request?.type === 'snapshot' && !answers)
        await route.fulfill({ status: 500, json: { error: { code: 'operation_failed', message: 'database is locked' } } });
      else await route.fallback();
    });
    await page.goto('/settings?section=import');
    await page.getByRole('button', { name: 'Choose file to import', exact: true }).click();
    const preview = page.getByTestId('exchange-preview');
    await expect(preview.getByText('Loading languages…', { exact: true })).toBeVisible();
    await expect(preview.getByText(/^Install this language/)).toHaveCount(0);
    answers = true;
    await page.getByRole('button', { name: 'Retry loading settings', exact: true }).click();
    await preview.getByRole('button', { name: /^Import English/ }).click();
    await expect(preview.getByText('1 added · 0 already here', { exact: true })).toBeVisible();
  } finally {
    await rm(work, { recursive: true, force: true });
  }
});
