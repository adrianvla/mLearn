/// <reference types="node" />
import { readFile, rm, writeFile } from 'node:fs/promises';
import { createServer, type Server } from 'node:http';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import { crc32 } from 'node:zlib';
import { expect, type Locator, type Page } from '@playwright/test';
import { toneWav } from './fixture';

const PICTURE = path.join(process.cwd(), 'tests/fixtures/exchange/river.png');

/** A local AnkiConnect stand-in: one deck with a mapped note, a note type mLearn can't be sure about, and review history. */
export async function fakeAnki() {
  const added: Record<string, unknown>[] = [];
  const notes = [
    { noteId: 1700000000101, modelName: 'Basic', tags: ['anki'], mod: 1700000500, cards: [17001],
      fields: { Front: { value: 'shore', order: 0 }, Back: { value: 'the land along a river', order: 1 } } },
    { noteId: 1700000000102, modelName: 'Cloze', tags: [], mod: 1700000500, cards: [17002],
      fields: { Text: { value: 'The {{c1::river}} is wide.', order: 0 } } },
  ];
  const reviews: Record<number, unknown[]> = { 17001: [{ id: 1700000100000, ease: 3, ivl: 4, time: 5200, type: 1 }] };
  const decks = { Default: 1, Vocabulary: 2 };
  const kinds = { Basic: 1, Cloze: 2 };
  const results: Record<string, (params: any) => unknown> = {
    version: () => 6, deckNames: () => Object.keys(decks), modelNames: () => Object.keys(kinds),
    deckNamesAndIds: () => decks, modelNamesAndIds: () => kinds,
    modelTemplates: ({ modelName }) => modelName === 'Basic' ? { 'Card 1': { Front: '{{Front}}', Back: '{{FrontSide}}<hr id=answer>{{Back}}' } }
      : { Cloze: { Front: '{{cloze:Text}}', Back: '{{cloze:Text}}' } },
    modelFieldNames: ({ modelName }) => modelName === 'Basic' ? ['Front', 'Back'] : ['Text'],
    findCards: ({ query }) => query === 'deck:filtered' || query.includes('Default') ? [] : notes.flatMap(note => note.cards),
    cardsInfo: params => notes.flatMap(note => note.cards.filter(card => params.cards.includes(card))
      .map(card => ({ cardId: card, note: note.noteId, ord: 0, deckName: 'Vocabulary', modelName: note.modelName }))),
    findNotes: () => notes.map(note => note.noteId),
    notesInfo: params => notes.filter(note => params.notes.includes(note.noteId)),
    getReviewsOfCards: () => reviews,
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
  /** The learner answers the card that was sent last, over there, and it comes again after `days`. */
  const answerSent = (days: number) => {
    const { Front, Back } = added.at(-1) as { Front: string; Back: string };
    notes.push({ noteId: 1800000000000 + added.length, modelName: 'Basic', tags: [], mod: 1800000500, cards: [18000 + added.length],
      fields: { Front: { value: Front, order: 0 }, Back: { value: Back, order: 1 } } });
    reviews[18000 + added.length] = [{ id: 1700000300000, ease: 3, ivl: days, time: 4100, type: 1 }];
  };
  return { url: `http://127.0.0.1:${address.port}`, added, answerSent,
    close: () => new Promise<void>(resolve => { server.closeAllConnections(); server.close(() => resolve()); }) };
}

/** Every set of cards with every column, one press away from the plain question. */
export async function openAdvanced(page: Page) {
  await page.getByTestId('staged-cards').getByRole('button', { name: 'Advanced', exact: true }).click({ timeout: 60_000 });
}

/** Drops files on Home, as the desktop host reports it. Call it before the page is opened, then drop. */
export async function dropper(page: Page, url: string) {
  let handler: number | null = null;
  // Another page registers anew. Going on within the app is no such request.
  page.on('request', request => { if (request.isNavigationRequest() && request.frame() === page.mainFrame()) handler = null; });
  await page.addInitScript(() => {
    Object.defineProperty(window, '__TAURI_EVENT_PLUGIN_INTERNALS__', { value: { unregisterListener(_event: string, id: number) {
      Reflect.get(window, '__TAURI_INTERNALS__').unregisterCallback(id);
    } } });
  });
  // The window registers for entering and moving before it registers for dropping, one after the other.
  await page.route(`${url}/invoke`, async route => {
    const { command, args } = route.request().postDataJSON() ?? {};
    if (command === 'plugin:event|unlisten') {
      if (args.eventId === handler) handler = null;
      return route.fulfill({ json: { value: null } });
    }
    if (command !== 'plugin:event|listen') return route.fallback();
    if (args.event === 'tauri://drag-drop') handler = args.handler;
    await route.fulfill({ json: { value: args.handler } });
  });
  return async (...paths: string[]) => {
    // Home registers anew once it knows the language, and takes nothing while it opens something.
    await expect(page.getByRole('button', { name: 'Open document', exact: true })).toBeEnabled({ timeout: 30_000 });
    await expect.poll(() => page.evaluate(({ handler, paths }) => {
      const callback = Reflect.get(window, `_${handler}`);
      if (typeof callback !== 'function') return false;
      callback({ event: 'tauri://drag-drop', id: handler, payload: { paths, position: { x: 0, y: 0 } } });
      return true;
    }, { handler, paths }), { message: 'nobody takes dropped files' }).toBe(true);
  };
}

/** What the learner does with a note type that nobody can be sure about: its language, each field, and that it is right. */
export async function setUp(page: Page, list: Locator, name: string, language: string, fields: Record<string, string>) {
  const type = list.getByTestId('imported-set').filter({ hasText: name });
  const choose = async (label: string, value: string) => {
    const select = type.getByRole('combobox', { name: new RegExp(`^${label}\\b`) });
    if (await select.textContent() === value) return;
    await select.click();
    await page.getByRole('option', { name: value, exact: true }).click();
    await expect(select).toHaveText(value);
    await expect(select).toBeEnabled();
  };
  await choose('Language of', language);
  for (const [field, part] of Object.entries(fields)) await choose(`${field} is`, part);
  const right = type.getByRole('button', { name: /is right$/ });
  if (await right.isVisible()) await right.click();
  await expect(type.getByTestId('imported-set-state')).toHaveText('Ready');
}

/** A zip file of stored entries, the container of Anki packages and mLearn archives. */
export function zip(entries: Record<string, Buffer>): Buffer {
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

/** The next file the app asks for, and where it saves one. */
export async function pickThrough(page: Page, url: string, picks: { source: string; destination: string }) {
  await page.route(`${url}/invoke`, async route => {
    const body = route.request().postDataJSON();
    if (body?.command === 'pick_exchange_source') await route.fulfill({ json: { value: picks.source } });
    else if (body?.command === 'pick_exchange_destination') await route.fulfill({ json: { value: picks.destination } });
    else await route.fallback();
  });
}

/** Two notes as Anki exports them: one with a picture, a sound, a lost picture, an extra field and two reviews. */
export async function ankiPackage(work: string, file: string) {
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

/** One note type in several decks, as Anki exports it. */
export async function decksOf(directory: string, decks: Record<string, readonly (readonly [string, string])[]>) {
  const collection = path.join(directory, 'collection.anki2'), file = path.join(directory, 'Words.apkg');
  const db = new DatabaseSync(collection);
  db.exec(`CREATE TABLE col(models TEXT, decks TEXT); CREATE TABLE notes(id INTEGER, guid TEXT, mid INTEGER, mod INTEGER, tags TEXT, flds TEXT);
    CREATE TABLE cards(id INTEGER, nid INTEGER, ord INTEGER, did INTEGER, odid INTEGER); CREATE TABLE revlog(id INTEGER, cid INTEGER, ease INTEGER, ivl INTEGER, time INTEGER)`);
  const names = Object.keys(decks);
  db.prepare('INSERT INTO col VALUES(?,?)').run(JSON.stringify({ 1: { name: '型', flds: ['詞', 'Meaning'].map((name, ord) => ({ name, ord })),
    tmpls: [{ name: 'Card 1', ord: 0, qfmt: '{{詞}}', afmt: '{{FrontSide}}<hr id=answer>{{Meaning}}' }] } }),
  JSON.stringify(Object.fromEntries(names.map((name, at) => [at + 1, { name }]))));
  let id = 1700000000000;
  for (const [at, name] of names.entries()) for (const fields of decks[name]) {
    id += 1;
    db.prepare('INSERT INTO notes VALUES(?,?,1,1700000500,?,?)').run(id, `note${id}`, '', fields.join('\u001f'));
    db.prepare('INSERT INTO cards VALUES(?,?,0,?,0)').run(id, id, at + 1);
  }
  db.close();
  await writeFile(file, zip({ 'collection.anki2': await readFile(collection), media: Buffer.from('{}') }));
  await rm(collection);
  return file;
}
