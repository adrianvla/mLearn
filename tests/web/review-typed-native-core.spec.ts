/// <reference types="node" />
import { createHash } from 'node:crypto';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, installPackage, test, type NativeCore } from './journeys/fixture';
import { mainLink, named } from './words';

const DAY = 86_400_000;
const german = { package: 'example.german', name: 'german', label: 'Deutsch', words: [['Haltestelle', 'stop'], ['Haltestrecke', 'stopping distance'],
  ['Straßenbahnhaltestelle', 'tram stop'], ['Handstelle', 'grip']] };
/** Two words on cards that the learner mixes up, a text that is one word, one that is a slip, and what it is a slip of. */
const languages = [
  { language: 'English', id: 'org.mlearn.english', words: ['promise', 'premise'], exact: ['walked', 'walk'], slip: ['proposel', 'proposal'], none: 'xqzt' },
  { language: 'Japanese', id: 'org.mlearn.japanese', words: ['約束', '食べる'], exact: ['会った', '会う'], slip: ['だるぇい', '怠い'], none: 'くぁせどり' },
  { language: 'Deutsch', id: german.package, words: ['Haltestelle', 'Haltestrecke'], exact: ['Straßenbahnhaltestelle', 'Straßenbahnhaltestelle'], slip: ['Handstele', 'Handstelle'], none: 'Regenschirm' },
] as const;

async function meet(client: RuntimeClient, file: string, id: string, word: string) {
  await writeFile(file, `${word}\n`);
  const opened = await client.openDocument(file, id);
  const found = (await client.analyzeDocument(opened.source.id, null)).blocks.flatMap(block => block.tokens).flatMap(token => token.candidates);
  return client.lookUp(named(id, found[0]!.item));
}

/** Two cards the learner once missed in Review and said to mix up, and a Review that asks what one was taken for. */
async function mixedUp(client: RuntimeClient, native: NativeCore, id: string, known: readonly Awaited<ReturnType<RuntimeClient['lookUp']>>[]) {
  for (const one of known) {
    const saved = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial(id), phrase: one.item.shown[0]!.v, targetId: one.item.item,
      packageRevision: one.packageRevision, meaning: one.item.senses?.[0]?.definitions[0] ?? 'meaning' }));
    if (saved.status !== 'saved') throw new Error('The card was not saved');
  }
  // Review may ask in any direction, so each was missed before and is mixed up.
  const pairs = Object.keys(known[0]!.item.main).filter(ability => known.every(one => one.item.main[ability]))
    .map(ability => known.map(one => mainLink(one, ability)));
  const db = new DatabaseSync(path.join(native.profile, 'profile.sqlite3'), { timeout: 5_000 });
  try {
    const save = db.prepare('INSERT INTO event(id,body) VALUES(?,?)');
    const stamp = (c: number) => ({ by: 'earlier', c, t: Date.now() - 3 * DAY, z: 0 });
    const add = (name: string, body: object) => save.run(createHash('sha256').update(name).digest('hex').slice(0, 32), JSON.stringify(body));
    pairs.flat().forEach((need, at) => add(`missed-${at}`, { k: 'answer/1', environment: 'review', rel: { [id]: '1' }, cue: [], scaffolds: [],
      origin: stamp(at + 1), task: 'asked', parts: [{ need, got: 'wrong', judge: 'self' }] }));
    pairs.forEach(([on, other], at) => add(`mixed-${at}`, { k: 'say/1', environment: 'review', rel: { [id]: '1' }, stamp: stamp(100 + at), cue: [], scaffolds: [],
      said: { mixed: { on: [on], with: [other] } } }));
    db.exec('UPDATE here SET rules=0');
  } finally { db.close(); }
  await native.crashRestart();
  let { session } = await client.review(client.prepareReviewStart({ kind: 'continuous' }));
  while (session.encounter) {
    const { id: encounterId, targets } = session.encounter;
    session = (await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId }))).session;
    session = (await client.review(client.prepareReviewMutation(session, { kind: 'submit', response: { encounterId,
      grades: targets.map(target => ({ targetId: target.id, quality: 'missed', way: 'remembered', easy: false })) } }))).session;
    if (session.mixUp) return session;
    session = (await client.review(client.prepareReviewMutation(session, { kind: 'next' }))).session;
  }
  throw new Error('No miss asked what it was taken for');
}

/** What was said about mix-ups in this Review, and what of it was taken back. */
function said(native: NativeCore) {
  const db = new DatabaseSync(path.join(native.profile, 'profile.sqlite3'), { readOnly: true });
  try {
    const all = db.prepare('SELECT id,body FROM event ORDER BY n').all().map(row => ({ id: String(row.id), ...JSON.parse(String(row.body)) }));
    const undone = new Set(all.filter(event => event.k === 'edit/1' && event.change === 'undo').map(event => event.of));
    return all.filter(event => event.said?.mixed && event.stamp.by !== 'earlier')
      .map(event => ({ text: event.said.mixed.text ?? null, with: event.said.mixed.with ?? [], counts: !undone.has(event.id) }));
  } finally { db.close(); }
}
const wide = (page: Page) => page.evaluate(() => document.documentElement.scrollWidth - document.documentElement.clientWidth);

for (const { language, id, words, exact, slip, none } of languages) for (const width of [390, 1280])
  test(`a typed guess is understood only where it is certain, and can be taken back, for ${language} at ${width}px @review`, async ({ page, nativeCore }, info) => {
    test.setTimeout(240_000);
    await page.setViewportSize({ width, height: 844 });
    if (id === german.package) await nativeCore.offerStandIn(german);
    await installPackage(page, language);
    const client = createRuntimeBrowserClient(nativeCore);
    const known = [];
    for (const word of words) known.push(await meet(client, info.outputPath('word.txt'), id, word));
    const session = await mixedUp(client, nativeCore, id, known);
    const question = page.getByTestId('review-mix-up'), field = question.getByRole('textbox', { name: 'Something else', exact: true });
    const picture = (name: string) => page.screenshot({ path: info.outputPath(`5-typed-${language.toLowerCase()}-${name}-${width}.png`) });
    const type = async (text: string) => { await field.fill(text); await field.press('Enter'); };
    /** The same question again, as it was before anything was typed. */
    const again = async () => {
      const db = new DatabaseSync(path.join(nativeCore.profile, 'profile.sqlite3'), { timeout: 5_000 });
      try { db.prepare('UPDATE review_sessions SET projection=? WHERE id=?').run(JSON.stringify(session), session.id); db.exec('DELETE FROM review_receipts'); } finally { db.close(); }
      await page.goto('/');
      await page.goto(`/review?sessionId=${session.id}`);
      await expect(question).toBeVisible();
    };

    await page.goto(`/review?sessionId=${session.id}`);
    await type(exact[0]);
    const notThis = question.getByRole('button', { name: 'Not this word', exact: true });
    // The same word is not said twice.
    await expect(question).toContainText((exact[0] as string) === exact[1] ? `Taken as “${exact[1]}”.` : `“${exact[0]}” was taken as “${exact[1]}”.`);
    await expect(notThis).toBeInViewport({ ratio: 1 });
    expect(await wide(page)).toBeLessThanOrEqual(0);
    await picture('taken');
    expect(said(nativeCore).map(({ text, counts }) => [text, counts])).toEqual([[exact[0], true], [null, true]]);
    // It is there after a restart too, and one press takes only the word back.
    await page.reload();
    await notThis.click();
    await expect(question).toHaveCount(0);
    expect(said(nativeCore).map(({ text, counts }) => [text, counts])).toEqual([[exact[0], true], [null, false]]);

    await again();
    await type(slip[0]);
    const close = question.getByRole('button', { name: slip[1], exact: true }), asWritten = question.getByRole('button', { name: 'As I wrote it', exact: true });
    await expect(close).toBeVisible();
    await expect(asWritten).toBeInViewport({ ratio: 1 });
    const offered = await question.getByRole('button').count() - 1;
    await expect(question).toContainText(offered === 1 ? 'Did you mean this word?' : `Did you mean one of these ${offered} words?`);
    expect(await question.getByRole('button').count(), 'three words and the text at most').toBeLessThanOrEqual(4);
    expect(await wide(page)).toBeLessThanOrEqual(0);
    await picture('close');
    // Nothing is matched before the learner taps it.
    expect(said(nativeCore).at(-1)).toMatchObject({ text: slip[0], with: [] });
    await asWritten.click();
    await expect(question).toHaveCount(0);
    expect(said(nativeCore).at(-1)).toMatchObject({ text: slip[0], with: [], counts: true });

    await again();
    await type(slip[0]);
    await close.click();
    await expect(question).toHaveCount(0);
    expect(said(nativeCore).at(-1)).toMatchObject({ text: null, counts: true });

    await again();
    await type(none);
    await expect(question).toHaveCount(0);
    expect(said(nativeCore).at(-1)).toMatchObject({ text: none, with: [], counts: true });
  });

for (const width of [390, 1280]) test(`a language without a text asks for nothing that has to be typed, at ${width}px @review`, async ({ page, nativeCore }, info) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width, height: 844 });
  await nativeCore.offerTide();
  await installPackage(page, 'Tide');
  const client = createRuntimeBrowserClient(nativeCore);
  const known = [];
  for (const sign of ['boat', 'wave']) known.push(await client.lookUp(named('example.tide', `tide:sign/${sign}`)));
  const session = await mixedUp(client, nativeCore, 'example.tide', known);
  await page.goto(`/review?sessionId=${session.id}`);
  await expect(page.getByTestId('review-mix-up').getByRole('button', { name: 'Skip', exact: true })).toBeVisible();
  await expect(page.getByTestId('review-mix-up').getByRole('button')).toHaveCount(2);
  await expect(page.getByRole('textbox')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath(`5-typed-tide-${width}.png`) });
});
