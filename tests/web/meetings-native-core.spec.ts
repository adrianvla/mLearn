/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { closeInspector, openSaved } from './inspector-knowledge';
import { openNativeConversation } from './messenger-native-fixture';
import { createVideo, expect, installPackage, test, type NativeCore } from './journeys/fixture';

const english = 'org.mlearn.english';
interface Meeting {
  readonly environment: string;
  readonly from: { readonly id: string; readonly revision: string };
  readonly occ: readonly { readonly dots?: readonly string[]; readonly cand?: readonly (readonly string[])[]; readonly places: readonly [number, number][]; readonly when?: readonly [number, number] }[];
  readonly acts: readonly { readonly open?: { readonly entry: number }; readonly replay?: { readonly source: readonly [number, number] } }[];
  readonly scaffolds: readonly { readonly scaffold: { readonly kind: string; readonly gives: Record<string, string> } }[];
}

/** What the history of a profile holds, read beside the running app. */
function history(profile: string, kind: string) {
  const db = new DatabaseSync(path.join(profile, 'profile.sqlite3'), { readOnly: true });
  try {
    return db.prepare('SELECT body FROM event ORDER BY n').all()
      .map(row => JSON.parse(String(row.body))).filter(event => event.k === kind);
  } finally { db.close(); }
}
const met = (profile: string): Meeting[] => history(profile, 'meeting/1');
/** Where words were opened, once for each time. */
const lookedUp = (profile: string) => met(profile).flatMap(event => event.acts.filter(act => act.open).map(() => event.environment));

test('a watched film leaves what was met, looked up and played again, and no state @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-meetings-'));
  try {
    const video = path.join(directory, 'words.webm');
    const subtitles = path.join(directory, 'words.srt');
    await createVideo(video);
    await writeFile(subtitles, '1\n00:00:00,000 --> 00:00:10,000\ncat dog\n\n2\n00:00:20,000 --> 00:00:30,000\nbook house\n');
    await installPackage(page);
    const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
    const { source } = await client.openSource(video, english);
    await client.attachSubtitles(source.id, subtitles);
    await page.goto(`/watch?id=${encodeURIComponent(source.id)}`);
    const lines = page.getByTestId('subtitle-window');
    await lines.getByText('cat', { exact: true }).click();
    await expect(page.getByTestId('inspector-panel')).toBeVisible();
    await closeInspector(page);
    const film = page.locator('video');
    const to = (seconds: number) => film.evaluate((element: HTMLVideoElement, at) => new Promise<void>(resolve => {
      element.addEventListener('seeked', () => resolve(), { once: true });
      element.currentTime = at;
    }), seconds);
    await to(25);
    await expect(lines.getByText('book', { exact: true })).toBeVisible();
    await expect.poll(() => met(nativeCore.profile).length).toBe(1);
    await to(22);
    await to(40);
    await expect(lines.getByText('book', { exact: true })).toHaveCount(0);
    await expect.poll(() => met(nativeCore.profile).length).toBe(2);

    const [first, second] = met(nativeCore.profile);
    expect(first.environment).toBe('watch');
    expect(first.from.id.startsWith(`${source.id}/`)).toBe(true);
    expect(second.from.id).not.toBe(first.from.id);
    expect(second.from.revision).toBe(first.from.revision);
    expect(first.occ.map(entry => entry.places)).toEqual([[[0, 3]], [[4, 7]]]);
    expect(first.occ[0].when).toEqual([0, 10_000]);
    expect(first.acts.map(act => act.open?.entry)).toEqual([0]);
    expect(first.scaffolds.map(shown => shown.scaffold.kind)).toEqual(['inspector']);
    expect(Object.keys(first.scaffolds[0].scaffold.gives).length).toBeGreaterThan(0);
    const replay = second.acts.find(act => act.replay)?.replay;
    expect(replay?.source.map(ms => Math.round(ms / 1000))).toEqual([22, 25]);
    // Meeting and looking up say nothing about what the learner knows.
    const word = await client.lookUp({ packageId: english, expectedRevision: null, item: String((first.occ[0].dots ?? first.occ[0].cand?.[0])?.[0]), seen: [] });
    expect(word.states).toEqual([]);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('a line counts as heard only while the film plays with its sound on, in the language of its words @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-heard-'));
  try {
    const subtitles = path.join(directory, 'words.srt');
    await writeFile(subtitles, ['cat', 'dog', 'book', 'house'].map((word, at) =>
      `${at + 1}\n00:00:${at}0,000 --> 00:00:${at}5,000\n${word}\n`).join('\n'));
    await installPackage(page);
    const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
    const lines = page.getByTestId('subtitle-window'), film = page.locator('video');
    const to = async (seconds: number, word: string | null) => {
      await film.evaluate((element: HTMLVideoElement, at) => new Promise<void>(resolve => {
        element.addEventListener('seeked', () => resolve(), { once: true });
        element.currentTime = at;
      }), seconds);
      if (word) await expect(lines.getByText(word, { exact: true })).toBeVisible();
      else await expect(lines.getByText(/./)).toHaveCount(0);
    };
    /** Plays until the film itself has gone on for a while, and pauses. */
    const play = async () => {
      const from = await film.evaluate((element: HTMLVideoElement) => element.currentTime);
      await page.getByRole('button', { name: 'Play', exact: true }).click();
      await expect.poll(() => film.evaluate((element: HTMLVideoElement) => element.currentTime)).toBeGreaterThan(from + 0.8);
      await page.getByRole('button', { name: 'Pause', exact: true }).click();
    };
    const open = async (name: string, language?: string) => {
      const video = path.join(directory, name);
      await createVideo(video, 'navy', language);
      const { source } = await client.openSource(video, english);
      await client.attachSubtitles(source.id, subtitles);
      await page.goto(`/watch?id=${encodeURIComponent(source.id)}`);
      await expect(lines.getByRole('button', { name: /^cat: / })).toBeVisible();
      return source.id;
    };
    const lookUp = async (word: string) => {
      await lines.getByRole('button', { name: new RegExp(`^${word}: `) }).click();
      await expect(page.getByTestId('inspector-panel')).toBeVisible();
    };
    const heard = (film: string) => met(nativeCore.profile).filter(event => event.from.id.startsWith(`${film}/`))
      .map(event => event.scaffolds.filter(shown => shown.scaffold.kind === 'source_sound').flatMap(shown => Object.keys(shown.scaffold.gives)));

    const first = await open('heard.webm', 'eng');
    // Never played.
    await lookUp('cat');
    await closeInspector(page);
    await to(7, null);
    await expect.poll(() => heard(first).length).toBe(1);
    await page.getByRole('button', { name: 'Mute', exact: true }).click();
    await to(11, 'dog');
    await play();
    await to(17, null);
    await expect.poll(() => heard(first).length).toBe(2);
    await film.evaluate((element: HTMLVideoElement) => { element.volume = 0; });
    await page.getByRole('button', { name: 'Unmute', exact: true }).click();
    await to(21, 'book');
    await play();
    await to(27, null);
    await expect.poll(() => heard(first).length).toBe(3);
    expect(heard(first)).toEqual([[], [], []]);

    await film.evaluate((element: HTMLVideoElement) => { element.volume = 1; });
    await to(31, 'house');
    await play();
    // Paused by now, but the line was heard.
    await lookUp('house');
    await page.getByTestId('inspector-panel').getByRole('button', { name: 'Known', exact: true }).click();
    await expect.poll(() => history(nativeCore.profile, 'say/1').length).toBe(1);
    const [said] = history(nativeCore.profile, 'say/1');
    expect(said.scaffolds.map((shown: { scaffold: { kind: string } }) => shown.scaffold.kind)).toContain('source_sound');
    await closeInspector(page);
    await to(37, null);
    await expect.poll(() => heard(first).length).toBe(4);
    const house = heard(first)[3]!;
    expect(house.length).toBeGreaterThan(0);
    expect(house.every(end => end.endsWith('>sound'))).toBe(true);

    // English subtitles under a film that says it speaks Japanese.
    const second = await open('other.webm', 'jpn');
    await play();
    await to(7, null);
    await expect.poll(() => heard(second)).toEqual([[]]);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('a word called Known in Watch is saved with where that was and the meaning that stood beside it @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-tap-'));
  try {
    const video = path.join(directory, 'words.webm');
    const subtitles = path.join(directory, 'words.srt');
    await createVideo(video);
    await writeFile(subtitles, '1\n00:00:00,000 --> 00:10:00,000\ncat dog\n');
    await installPackage(page);
    const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
    const { source } = await client.openSource(video, english);
    await client.attachSubtitles(source.id, subtitles);
    await page.goto(`/watch?id=${encodeURIComponent(source.id)}`);
    const line = page.getByTestId('subtitle-window');
    await expect(line.getByText('cat', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Live word translator', exact: true }).click();
    await expect(page.getByTestId('nearby-words').getByRole('button', { name: / · cat$/ })).toBeVisible();
    await line.getByText('cat', { exact: true }).click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Known', exact: true }).click();
    await expect(inspector.getByTestId('knowledge-state')).toHaveText('Known');

    const [said] = history(nativeCore.profile, 'say/1');
    expect(said.environment).toBe('watch');
    const beside = said.scaffolds.find((shown: { scaffold: { kind: string } }) => shown.scaffold.kind === 'meaning_beside');
    expect(Object.keys(beside?.scaffold.gives ?? {})).toEqual([said.said.known]);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('a page that was read leaves its words once, also when the reader is closed by leaving @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await installPackage(page);
  const opened = await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), english);
  await page.goto(`/reader?id=${opened.source.id}`);
  const text = page.getByRole('document', { name: 'Document text' });
  await text.getByRole('button', { name: /^anywhere: / }).first().click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
  await closeInspector(page);
  expect(met(nativeCore.profile)).toEqual([]);
  await page.getByRole('button', { name: 'Home', exact: true }).first().click();
  await expect.poll(() => met(nativeCore.profile).filter(event => event.acts.length).length).toBe(1);
  const meetings = met(nativeCore.profile);
  expect(meetings.every(event => event.environment === 'reader' && event.occ.length > 0)).toBe(true);
  expect(new Set(meetings.map(event => event.from.id)).size).toBe(meetings.length);
  const [looked] = meetings.filter(event => event.acts.length);
  expect(looked.occ.length).toBeGreaterThan(5);
});

test('a reply that was read leaves its words once, and what the learner wrote leaves nothing @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Give an example with children and a zebra.');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
  await expect(analysis).toBeEnabled();
  await analysis.click();
  await page.getByRole('button', { name: 'Children: untracked', exact: true }).click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
  await closeInspector(page);
  await page.getByRole('button', { name: 'Home', exact: true }).first().click();
  await expect.poll(() => met(nativeCore.profile).length).toBe(1);
  const [reply] = met(nativeCore.profile);
  expect(reply.environment).toBe('messenger');
  expect(JSON.stringify(reply.occ)).toContain('wordnet:child');
  expect(JSON.stringify(reply.occ)).not.toContain('zebra');
  expect(reply.acts.filter(act => act.open)).toHaveLength(1);
  expect(reply.scaffolds.map(shown => shown.scaffold.kind)).toContain('inspector');
  const word = await client.lookUp({ packageId: english, expectedRevision: null, item: 'wordnet:child', seen: [] });
  expect(word.states).toEqual([]);
});

test('a word that Watch opens again for a saved card was looked up again @watch @inspector @material', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-return-'));
  try {
    const video = path.join(directory, 'words.webm');
    const subtitles = path.join(directory, 'words.srt');
    await createVideo(video);
    await writeFile(subtitles, '1\n00:00:00,000 --> 00:10:00,000\ncat dog\n');
    await installPackage(page);
    const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
    const { source } = await client.openSource(video, english);
    await client.attachSubtitles(source.id, subtitles);
    await page.goto(`/watch?id=${encodeURIComponent(source.id)}`);
    await page.getByTestId('subtitle-window').getByText('cat', { exact: true }).click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Save cat', exact: true }).click();
    await openSaved(inspector);
    await expect(page.getByRole('heading', { name: 'Edit Material', exact: true })).toBeVisible();
    await expect.poll(() => lookedUp(nativeCore.profile)).toEqual(['watch']);
    await page.getByRole('button', { name: 'Return to source', exact: true }).click();
    await expect(inspector).toBeVisible();
    await closeInspector(page);
    await page.getByRole('button', { name: 'Home', exact: true }).first().click();
    await expect.poll(() => lookedUp(nativeCore.profile)).toEqual(['watch', 'watch']);
    const again = met(nativeCore.profile).filter(event => event.acts.some(act => act.open)).at(-1);
    expect(again?.scaffolds.map(shown => shown.scaffold.kind)).toContain('inspector');
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});

test('a word opened in a captured message was looked up @messenger @inspector @material', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  await openNativeConversation(page, nativeCore);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('Give an example with children.');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
  await expect(analysis).toBeEnabled();
  await analysis.click();
  await page.getByRole('button', { name: 'Children: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  await inspector.getByRole('button', { name: 'Save Children', exact: true }).click();
  await expect(inspector.getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
  await closeInspector(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Material', exact: true }).click();
  await expect.poll(() => lookedUp(nativeCore.profile)).toEqual(['messenger']);
  await page.getByRole('button', { name: 'Return to source: Children', exact: true }).click();
  const original = page.getByRole('dialog', { name: 'Captured message', exact: true });
  await original.getByRole('button', { name: 'Children: untracked', exact: true }).click();
  await expect(inspector).toBeVisible();
  await closeInspector(page);
  await original.getByRole('button', { name: 'Close captured source', exact: true }).click();
  await page.getByRole('button', { name: 'Home', exact: true }).first().click();
  await expect.poll(() => lookedUp(nativeCore.profile)).toEqual(['messenger', 'messenger']);
});

for (const [how, leave] of [
  ['the page is loaded again', async (page: Page) => { await page.reload(); }],
  // Nothing in the page runs any more, as when the desktop app is quit or the system ends it.
  ['the app is quit', async (page: Page, native: NativeCore) => {
    const address = page.url();
    await page.route(`${native.url}/invoke`, route => route.abort());
    await page.goto('about:blank');
    await page.unroute(`${native.url}/invoke`);
    await native.crashRestart();
    await page.goto(address);
  }],
  ['the app goes to the background and is ended there', async (page: Page, native: NativeCore) => {
    await page.evaluate(() => {
      Object.defineProperty(document, 'visibilityState', { configurable: true, value: 'hidden' });
      document.dispatchEvent(new Event('visibilitychange'));
    });
    await expect.poll(() => met(native.profile).filter(event => event.acts.length).length).toBe(1);
    await native.crashRestart();
    await page.reload();
  }],
] as const) test(`what was met is saved once when ${how} @reader`, async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await installPackage(page);
  const opened = await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), english);
  await page.goto(`/reader?id=${opened.source.id}`);
  const text = page.getByRole('document', { name: 'Document text' });
  await text.getByRole('button', { name: /^anywhere: / }).first().click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
  await closeInspector(page);
  await leave(page, nativeCore);
  await expect(text.getByRole('button', { name: /^anywhere: / }).first()).toBeVisible();
  const looked = () => met(nativeCore.profile).filter(event => event.acts.length);
  await expect.poll(() => looked().length).toBe(1);
  expect(looked()[0].occ.length).toBeGreaterThan(5);
  // Leaving the reader afterwards ends the second visit and adds nothing to the first.
  await page.getByRole('button', { name: 'Home', exact: true }).first().click();
  await expect(text).toHaveCount(0);
  expect(looked()).toHaveLength(1);
});
