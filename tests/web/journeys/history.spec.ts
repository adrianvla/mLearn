import { randomUUID } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import type { ReviewEncounter } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { startRuntimeBrowserQa } from '../../../tools/runtime-browser-qa.mjs';
import { attachNativeCore, createVideo, expect, installPackage, test } from './fixture';
import { closeInspector } from '../inspector-knowledge';

const packageId = 'org.mlearn.english';
interface Event { readonly k: string; readonly at?: string; readonly acts?: readonly Record<string, unknown>[]; readonly change?: unknown; readonly link?: string; readonly ms?: { readonly answered: number; readonly submitted: number }; readonly said?: unknown }

/** The whole history of a profile as it is stored, oldest first. */
function history(profile: string): (Event & { readonly id: string })[] {
  const db = new DatabaseSync(path.join(profile, 'profile.sqlite3'), { readOnly: true });
  try {
    return db.prepare('SELECT id, body FROM event ORDER BY n').all().map(row => ({ ...JSON.parse(String(row.body)), id: String(row.id) }));
  } finally { db.close(); }
}
const kinds = (profile: string, k: string) => history(profile).filter(event => event.k === k);
/** The first link a card asks about. */
function asked(encounter: ReviewEncounter | null | undefined): string {
  const link = encounter?.targets[0]?.link;
  if (!link) throw new Error('No card is open');
  return link;
}
const names = (profile: string) => history(profile).map(event => event.id).sort();

async function pair(host: Page, guest: Page, hostClient: RuntimeClient) {
  await host.goto('/settings?section=devices');
  await guest.goto('/settings?section=devices');
  await host.getByRole('button', { name: 'Show pairing PIN', exact: true }).click();
  const pin = await host.getByTestId('device-pin').innerText();
  const { port } = await hostClient.devices({ kind: 'status' });
  await guest.getByLabel('Address and port', { exact: true }).fill(`127.0.0.1:${port}`);
  await guest.getByLabel('Pairing PIN', { exact: true }).fill(pin);
  await guest.getByRole('button', { name: 'Pair and sync', exact: true }).click();
  await expect(guest.getByText(/^Last sync /)).toBeVisible();
  await expect(host.getByTestId('device-pin')).toHaveCount(0);
}
async function sync(host: RuntimeClient, guest: RuntimeClient) {
  const [hostPeer] = (await host.devices({ kind: 'status' })).peers;
  const [guestPeer] = (await guest.devices({ kind: 'status' })).peers;
  const { port } = await host.devices({ kind: 'receive', peer: hostPeer.id });
  await guest.devices({ kind: 'connect', peer: guestPeer.id, address: `127.0.0.1:${port}`, pin: null });
  await expect.poll(async () => (await host.devices({ kind: 'status' })).port).toBeNull();
  expect((await host.devices({ kind: 'status' })).failed).toBe(false);
}

test('a learner watches, reads, reviews, corrects a slip, syncs and restores, and every step stays in the history @watch @reader @review @settings @knowledge', async ({ page, browser, nativeCore }, info) => {
  test.setTimeout(280_000);
  page.setDefaultTimeout(20_000);
  const guest = await startRuntimeBrowserQa({ profile: `.mlearn/history/profiles/${randomUUID()}` });
  const phone = await browser.newPage({ viewport: { width: 390, height: 844 } });
  phone.setDefaultTimeout(20_000);
  const work = await mkdtemp(path.join(tmpdir(), 'mlearn-history-'));
  const [a, b] = [createRuntimeBrowserClient(nativeCore), createRuntimeBrowserClient(guest)];
  const here = nativeCore.profile;
  try {
    await attachNativeCore(phone, guest);
    await installPackage(page);
    await installPackage(phone);

    // Watches a film, looks five words up and saves them.
    const video = path.join(work, 'words.webm');
    await createVideo(video);
    await writeFile(path.join(work, 'words.srt'), '1\n00:00:00,000 --> 00:00:10,000\ncat dog book house river\n\n2\n00:00:20,000 --> 00:00:30,000\ntree bird\n');
    const { source } = await a.openSource(video, packageId);
    await a.attachSubtitles(source.id, path.join(work, 'words.srt'));
    await page.goto(`/watch?id=${encodeURIComponent(source.id)}`);
    const inspector = page.getByTestId('inspector-panel');
    for (const word of ['cat', 'dog', 'book', 'house', 'river']) {
      await page.getByTestId('subtitle-window').getByText(word, { exact: true }).click();
      await inspector.getByRole('button', { name: `Capture ${word}`, exact: true }).click();
      await expect(inspector.getByRole('button', { name: `Open saved ${word}: revision 1`, exact: true })).toBeVisible();
      await closeInspector(page);
    }
    await page.getByRole('button', { name: 'Home', exact: true }).first().click();
    await expect.poll(() => kinds(here, 'met/1').length).toBe(1);
    expect(kinds(here, 'met/1')[0].acts?.filter(act => 'open' in act)).toHaveLength(5);

    // Reads a page and looks a word up.
    const book = await a.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), packageId);
    await page.goto(`/reader?id=${book.source.id}`);
    await page.getByTestId('reader-document-ready').getByRole('button', { name: /^Children: / }).first().click();
    await expect(inspector).toBeVisible();
    await closeInspector(page);
    await page.getByRole('button', { name: 'Home', exact: true }).first().click();
    await expect.poll(() => kinds(here, 'met/1').filter(event => event.at === 'reader').length).toBeGreaterThan(0);

    // Reviews. Each card is asked in both directions, and the second one was seen a moment before,
    // so it proves nothing. One of the first answers was a slip, noticed at least three answers later.
    await page.getByTestId('home-open-review').click();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await page.getByRole('textbox', { name: 'Finite Review limit', exact: true }).fill('6');
    await page.getByRole('button', { name: 'Start finite Review', exact: true }).click();
    const tested: string[] = [];
    const helped: boolean[] = [];
    const session = async () => (await a.reviewSessions())[0];
    const opened = async (completed: number) => {
      await expect.poll(async () => { const now = await session(); return [now?.completed, !!now?.encounter]; }).toEqual([completed, true]);
      return (await session())?.encounter;
    };
    for (let answered = 0; answered < 5; answered++) {
      const card = await opened(answered);
      tested.push(asked(card));
      helped.push(!!card?.conditions.assistance.length);
      await page.getByRole('button', { name: 'Reveal', exact: true }).click();
      // A card that tests two things at once rates them together.
      await page.getByRole('button', { name: /^(All )?Fluent$/ }).click();
    }
    expect(helped).toContain(true);
    // The order of the cards differs from profile to profile. The slip is an answer that counted.
    const wrong = helped[2] ? 1 : 2;
    expect(helped[wrong]).toBe(false);
    const before = await opened(5);
    const correcting = page.getByText('Correcting an earlier answer', { exact: true });
    for (let earlier = 4; earlier >= wrong; earlier--) {
      await page.getByRole('button', { name: 'Undo', exact: true }).click();
      await expect.poll(async () => asked((await session())?.encounter)).toBe(tested[earlier]);
      await expect(correcting).toBeVisible();
    }
    await page.screenshot({ path: info.outputPath('correcting-three-back.png') });
    await page.getByRole('button', { name: /^(All )?Missed$/ }).click();
    await expect(correcting).toHaveCount(0);
    // Straight back to the card that was open, and the answers passed on the way are as they were.
    expect((await session())?.encounter).toEqual(before);
    const states = async (client: RuntimeClient) => {
      const found: string[] = [];
      for (const link of tested) found.push((await client.evidence({ link, after: null })).state);
      return found;
    };
    const now = helped.map((help, at) => help ? 'untracked' : at === wrong ? 'unknown' : 'known');
    expect(await states(a)).toEqual(now);
    expect(kinds(here, 'answer/1')).toHaveLength(5);
    for (const { ms } of kinds(here, 'answer/1')) {
      expect(ms?.answered).toBeGreaterThan(0);
      expect(ms?.submitted).toBeGreaterThanOrEqual(ms?.answered ?? Infinity);
    }
    expect(kinds(here, 'edit/1')).toHaveLength(1);
    const slip = (await a.evidence({ link: tested[wrong] ?? '', after: null })).items;
    expect(slip.map(item => [item.corrected, item.undone, item.now])).toEqual([[true, false, true]]);

    // What was asked is kept with every answer, in the words of the dictionary.
    const explained = kinds(here, 'def/1').map(event => event.link);
    for (const link of tested) expect(explained).toContain(link.split('>')[0]);
    // The phone gets everything, and says something itself.
    await pair(page, phone, a);
    expect(await states(b)).toEqual(now);
    const answers = (profile: string) => names(profile).filter(id => history(here).some(event => event.id === id));
    expect(answers(guest.profile)).toEqual(names(here));
    const looked = await b.lookUp({ packageId, expectedRevision: null, item: 'wordnet:tree', seen: [] });
    const tree = Object.values(looked.item.main)[0];
    if (!tree) throw new Error('The word has no link');
    await b.tap(b.prepareTap({ packageId, expectedRevision: null, item: 'wordnet:tree', seen: [] }, tree, 'known', []));

    // The desktop saves a backup, goes on, and puts the backup back.
    const file = path.join(work, 'mine.mlearnbackup');
    const backup = async (command: Record<string, unknown>) => JSON.parse(await nativeCore.invoke('runtime_execute', {
      request: JSON.stringify({ type: 'backup', command }) })).result;
    const saved = names(here);
    expect((await backup({ kind: 'create', path: file })).kind).toBe('created');
    await sync(a, b);
    expect((await a.evidence({ link: tree, after: null })).state).toBe('known');
    await a.tap(a.prepareTap({ packageId, expectedRevision: null, item: 'wordnet:tree', seen: [] }, tree, 'unknown', []));
    await sync(a, b);
    const all = names(here);
    // What each device said, and once what the link means.
    const added = history(here).filter(event => !saved.includes(event.id)).map(event => event.k);
    expect(added.sort()).toEqual(['def/1', 'say/1', 'say/1']);
    expect((await backup({ kind: 'restore', path: file })).kind).toBe('restored');
    expect(names(here)).toEqual(saved);
    expect((await a.evidence({ link: tree, after: null })).state).toBe('untracked');
    expect(await states(a)).toEqual(now);

    // After the restore the devices pair again, and what was missing comes back from the phone.
    for (const old of (await b.devices({ kind: 'status' })).peers) await b.devices({ kind: 'unpair', peer: old.id });
    await page.reload();
    await pair(page, phone, a);
    expect(names(here)).toEqual(all);
    expect(names(guest.profile)).toEqual(all);
    for (const client of [a, b]) {
      expect(await states(client)).toEqual(now);
      const { state, items } = await client.evidence({ link: tree, after: null });
      expect(state).toBe('unknown');
      expect(items.map(item => item.what)).toEqual([{ kind: 'said', said: 'unknown' }, { kind: 'said', said: 'known' }]);
    }
    await info.attach('history.json', { body: JSON.stringify(history(here), null, 1), contentType: 'application/json' });
  } finally {
    await phone.close();
    await guest.close();
    await rm(work, { recursive: true, force: true });
  }
});
