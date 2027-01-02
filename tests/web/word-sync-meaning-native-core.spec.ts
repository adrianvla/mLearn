/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { ReviewSession } from '@mlearn/contracts';
import { candidatesOf } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test } from './journeys/fixture';
import { mainLink, named } from './words';

test('Word Sync asks for the meaning that was read or saved, and a missed one comes back in Review @reader @review', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  const packageId = 'org.mlearn.english';
  await installPackage(page);
  const client = createRuntimeBrowserClient(nativeCore);
  // The screen prepares the word list before it asks for words.
  expect((await client.prepareItemList(client.prepareCollection(packageId))).phase).toBe('succeeded');
  const ability = (await client.describeLanguage(packageId)).catalog!.wordSyncAbilities![0]!;
  // As the screen asks.
  const query = (text: string) => ({ packageId, ability, limit: 32,
    filter: { kind: 'all' as const, filters: [{ kind: 'text' as const, text }, { kind: 'all' as const, filters: [] }] } });
  const offered = async (text: string, item: string) =>
    (await client.wordSyncCandidates(query(text))).find(one => one.itemId === item);

  // She reads the verb. The list names the skin of an animal.
  const file = info.outputPath('fox.txt');
  await writeFile(file, 'A fox hid under the bridge.\n');
  const { source } = await client.openDocument(file, packageId);
  const tokens = (await client.analyzeDocument(source.id, null)).blocks.flatMap(block => block.tokens);
  const hid = candidatesOf(tokens.find(token => token.text === 'hid'))[0]!;
  const { item, seen, hints } = hid;
  const verb = mainLink(await client.lookUp({ packageId, expectedRevision: null, item, seen, ...(hints ? { hints } : {}) }), ability);
  expect(verb).not.toBe(mainLink(await client.lookUp(named(packageId, hid.item)), ability));
  await page.goto(`/reader?id=${source.id}`);
  await expect(page.getByTestId('reader-document-ready').getByRole('button', { name: /^hid: / })).toBeVisible();
  // A text that only flew past was not met. The app notes the meeting once it counts, and saves it when she leaves.
  const count = (table: string) => {
    const db = new DatabaseSync(path.join(nativeCore.profile, 'profile.sqlite3'), { readOnly: true });
    try { return Number(db.prepare(`SELECT count(*) AS n FROM ${table}`).get()!.n); } finally { db.close(); }
  };
  await expect.poll(() => count('kept_meeting')).toBe(1);
  await page.getByRole('button', { name: 'Home', exact: true }).first().click();
  await expect.poll(() => count("event WHERE body->>'$.k'='meeting/1'")).toBe(1);
  expect((await offered('hide', hid.item))?.link).toBe(verb);

  // She saves the second meaning of another word.
  const bat = await client.lookUp(named(packageId, 'wordnet:bat'));
  const at = bat.meant.findIndex(links => links[ability] !== undefined && links[ability] !== bat.item.main[ability]);
  const saved = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial(packageId), phrase: 'bat', itemId: bat.item.item,
    packageRevision: bat.packageRevision, sense: bat.item.senses![at]!, meaning: bat.item.senses![at]!.texts[0]! }));
  expect(saved.status).toBe('saved');
  expect((await offered('bat', bat.item.item))?.link).toBe(bat.meant[at]![ability]);

  const answer = async (session: ReviewSession, quality: 'missed' | 'fluent') => {
    const encounter = session.encounter!;
    const shown = (await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }))).session;
    return (await client.review(client.prepareReviewMutation(shown, { kind: 'submit', response: { encounterId: encounter.id,
      grades: encounter.parts.map(part => ({ partId: part.id, quality, way: 'remembered', easy: false })) } }))).session;
  };
  const items = [(await offered('hide', hid.item))!];
  const sync = (await client.review(client.prepareReviewStart({ kind: 'word_sync', query: query('hide'), items }))).session;
  expect(sync.encounter?.parts.map(part => part.link)).toEqual([verb]);
  await answer(sync, 'missed');
  expect(await offered('hide', hid.item)).toBeUndefined();

  // Progress names the word of this answer, also when it is searched for.
  const progress = await client.progress({ scope: { packageId, list: 'knowledge', filter: query('hide').filter, sort: 'default', after: null },
    ability: null, after: null });
  expect(progress.items.map(item => item.word?.kind === 'listed' ? item.word.summary.itemId : null)).toEqual([hid.item]);

  // Review asks for the verb again, after the saved word.
  let session = (await client.review(client.prepareReviewStart({ kind: 'continuous' }))).session;
  const asked: { readonly word: string; readonly links: string[] }[] = [];
  while (session.encounter && asked.length < 6) {
    const { encounter } = session;
    asked.push({ word: 'itemId' in encounter ? encounter.itemId : encounter.materialId, links: encounter.parts.map(part => part.link) });
    session = (await client.review(client.prepareReviewMutation(await answer(session, 'fluent'), { kind: 'next' }))).session;
  }
  expect(asked).toContainEqual({ word: hid.item, links: [verb] });
});
