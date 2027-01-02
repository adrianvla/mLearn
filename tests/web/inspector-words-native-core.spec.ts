/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { mkdir, writeFile } from 'node:fs/promises';
import path from 'node:path';
import type { Locator, Page, TestInfo, Route } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, createVideo, execute, installPackage, type NativeCore } from './journeys/fixture';
import { fakeAnki } from './journeys/anki';
import { closeInspector } from './inspector-knowledge';
import { saveCard } from './learner-history';

const english = 'org.mlearn.english';
const japanese = 'org.mlearn.japanese';
/** German words, long ones too, in the package that takes any words. */
const german = { package: 'example.german', name: 'german', label: 'Deutsch', words: [['Haltestelle', 'stop'], ['Straßenbahnhaltestelle', 'tram stop']] };
const clientOf = (native: NativeCore) =>
  createRuntimeClient({ commandId: randomUUID, execute: request => native.invoke('runtime_execute', { request }) });

async function read(page: Page, native: NativeCore, info: TestInfo, packageId: string, text: string) {
  const file = info.outputPath(`${randomUUID()}.txt`);
  await writeFile(file, text);
  const { source } = await clientOf(native).openDocument(file, packageId);
  await page.goto(`/reader?id=${source.id}`);
  return page.getByTestId('reader-document-ready');
}

test('the form in the text names the word, and its first sense is told whole @inspector @reader @knowledge', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const client = clientOf(nativeCore);
  const inspector = page.getByTestId('inspector-panel');
  const shows = (text: string) => inspector.getByText(text, { exact: true });
  await installPackage(page, 'Japanese');

  const text = await read(page, nativeCore, info, japanese, 'つまり明日は学校です。庭に犬がゐる。橋を見る。\n');
  await text.getByRole('button', { name: /^つまり: / }).click();
  await expect(page.getByRole('dialog', { name: 'つまり', exact: true })).toHaveCount(1);
  await expect.soft(shows('that is to say, that is, in other words, I mean, that (this, it) means').first()).toBeVisible();
  await expect.soft(inspector.getByText(/^In text/)).toHaveCount(0);
  // The package knows which melody is meant, so there is one pill.
  await expect.soft(inspector.getByTestId('pronunciation-reading')).toHaveCount(1);
  // Each short meaning stands on a line of its own, under tags in the colours the package gives them.
  for (const meaning of ['that is to say', 'that is', 'in other words', 'I mean', 'that (this, it) means'])
    await expect.soft(shows(meaning)).toHaveCount(1);
  const ink = (label: string) => shows(label).first().evaluate(node => getComputedStyle(node).color);
  expect.soft(await ink('kana')).not.toBe(await ink('adverb'));
  await closeInspector(page);

  await text.getByRole('button', { name: /^ゐる: / }).click();
  await expect(page.getByRole('dialog', { name: 'ゐる', exact: true })).toHaveCount(1);
  await expect.soft(shows('to be (of animate objects), to exist').first()).toBeVisible();
  await expect.soft(inspector.getByText(/^In text/)).toHaveCount(0);
  await closeInspector(page);

  // A word with one single meaning says it once.
  await text.getByRole('button', { name: /^橋: / }).click();
  await expect(page.getByRole('dialog', { name: '橋', exact: true })).toHaveCount(1);
  await expect.soft(shows('noun')).toBeVisible();
  await expect.soft(shows('bridge')).toHaveCount(1);
  await closeInspector(page);

  await installPackage(page, 'English');
  const walk = await read(page, nativeCore, info, english, 'She walked past a giraffe.\n');
  await walk.getByRole('button', { name: 'walked: untracked', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'walk', exact: true })).toHaveCount(1);
  await expect.soft(shows('In text: walked')).toBeVisible();
  await expect.soft(shows('use one\'s feet to advance; advance by steps').first()).toBeVisible();
  await expect.soft(shows('verb').first()).toBeVisible();
  // Known is said about exactly the meaning on top.
  await inspector.getByRole('button', { name: 'Known', exact: true }).click();
  await expect(inspector.getByTestId('knowledge-state')).toHaveText('Known');
  const word = { packageId: english, item: 'wordnet:walk', expectedRevision: null, seen: [], hints: ['class/walk/v'] };
  expect((await client.lookUp(word)).states).toContainEqual({ link: 'en:written/walk/v01904930>sense', state: 'known' });
  await closeInspector(page);

  // One definition stays one meaning, whatever its punctuation, so it is said once and whole.
  await walk.getByRole('button', { name: /^giraffe: / }).click();
  await expect(page.getByRole('dialog', { name: 'giraffe', exact: true })).toHaveCount(1);
  await expect(shows('noun')).toBeVisible();
  await expect(inspector.getByText(/tallest living quadruped/)).toHaveCount(1);
});

test('a word tile gives the meaning of the form in the text, as the Inspector does @inspector @reader @watch @material', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const vocabulary = page.getByTestId('reader-side-panel');
  const verb = 'use one\'s feet to advance; advance by steps';
  await installPackage(page, 'Japanese');
  const showVocabulary = page.getByRole('button', { name: 'Show vocabulary', exact: true });
  await read(page, nativeCore, info, japanese, 'つまり明日は学校です。\n');
  await showVocabulary.click();
  await expect(vocabulary.getByText('that is to say, that is, in other words, I mean, that (this, it) means', { exact: true })).toBeVisible();
  await installPackage(page, 'English');
  await read(page, nativeCore, info, english, 'She walked home.\n');
  await showVocabulary.click();
  await expect.soft(vocabulary.getByText(verb, { exact: true })).toBeVisible();

  // Watch reads the same word tiles, in the line on screen and in its Vocabulary.
  await mkdir(info.outputDir, { recursive: true });
  const video = path.join(info.outputDir, 'Harbour.webm');
  const subtitles = path.join(info.outputDir, 'Harbour.srt');
  await createVideo(video);
  await writeFile(subtitles, '1\n00:00:00,000 --> 00:00:04,000\nShe walked home.\n\n2\n00:00:04,000 --> 00:10:00,000\nThe walk ended.\n');
  const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId: english });
  const sourceId = opened.window.source.id as string;
  await execute(nativeCore, { type: 'attach_subtitles', sourceId, path: subtitles });
  await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
  const line = page.getByTestId('subtitle-window');
  await expect(line.getByText('walked', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Live word translator', exact: true }).click();
  const live = page.getByTestId('nearby-words');
  await expect.soft(live.getByText(/^use one's feet to advance/)).toBeVisible();
  // The next line has the same word in another form, so its tile changes with it.
  await page.getByLabel('Local video player', { exact: true }).evaluate((player: HTMLVideoElement) => { player.currentTime = 5; });
  await expect(line.getByText('walk', { exact: true })).toBeVisible();
  await expect.soft(live.getByText('the act of traveling by foot', { exact: true })).toBeVisible();
  await expect.soft(live.getByText(/^use one's feet to advance/)).toHaveCount(0);
  await page.getByRole('button', { name: 'More', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Vocabulary', exact: true }).click();
  await expect.soft(page.getByRole('dialog', { name: 'Vocabulary', exact: true }).getByText(/^use one's feet to advance/)).toBeVisible();
});

test('the other entries of a word are listed at rest and open in place @inspector @reader', async ({ page, nativeCore }, info) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await installPackage(page, 'English');
  const inspector = page.getByTestId('inspector-panel');
  // "left" is a word of its own and a form of "leave".
  const text = await read(page, nativeCore, info, english, 'She left the house.\n');
  await text.getByRole('button', { name: /^left: / }).click();
  await expect(inspector.getByRole('button', { name: 'Inspect', exact: true })).toHaveAttribute('aria-expanded', 'false');
  const alternatives = inspector.getByRole('button', { name: /^Dictionary alternatives \(\d+\)$/ });
  await expect(alternatives).toHaveAttribute('aria-expanded', 'false');
  const count = Number((await alternatives.innerText()).match(/\d+/)?.[0]);
  await alternatives.focus();
  await page.keyboard.press('Enter');
  const others = inspector.getByTestId('inspector-alternatives').getByRole('button');
  await expect(others).toHaveCount(count);
  await others.filter({ hasText: /^leave/ }).first().click();
  // The entry opens with the way back to the first one in the same list, and the keyboard stays there.
  await expect(page.getByRole('dialog', { name: 'leave', exact: true })).toHaveCount(1);
  await expect(inspector.getByText('In text: left', { exact: true })).toBeVisible();
  await expect(alternatives).toBeFocused();
  await alternatives.click();
  await others.filter({ hasText: /^left/ }).first().click();
  await expect(page.getByRole('dialog', { name: 'left', exact: true })).toHaveCount(1);
  await expect(alternatives).toHaveText(`Dictionary alternatives (${count})`);
});

test('a control of the Inspector that is open still answers the pointer and a press @inspector @reader @material', async ({ page, nativeCore }, info) => {
  test.setTimeout(120_000);
  await installPackage(page, 'English');
  await saveCard(clientOf(nativeCore), 'bridge');
  const text = await read(page, nativeCore, info, english, 'The bridge is quiet.\n');
  await text.getByRole('button', { name: /^bridge: / }).click();
  for (const [name, state] of [['Inspect', 'aria-expanded'], ['mLearn', 'aria-expanded'], [/^Sense 1: /, 'aria-pressed']] as const) {
    const control = page.getByTestId('inspector-panel').getByRole('button', { name, exact: true });
    const look = () => control.evaluate(node => {
      const { backgroundColor, backgroundImage, boxShadow, filter, transform } = getComputedStyle(node);
      return [backgroundColor, backgroundImage, boxShadow, filter, transform].join(' | ');
    });
    const closed = await look();
    await control.click();
    await expect(control).toHaveAttribute(state, 'true');
    await page.mouse.move(0, 0);
    await expect.poll(look, `${name} looks open`).not.toBe(closed);
    const rest = await look();
    await control.hover();
    await expect.poll(look, `${name} answers the pointer`).not.toBe(rest);
    const hovered = await look();
    await page.mouse.down();
    await expect.poll(look, `${name} answers a press`).not.toBe(hovered);
    expect(await look()).not.toBe(rest);
    await page.mouse.up();
    // A chosen sense stays chosen; what was opened closes.
    await expect(control).toHaveAttribute(state, state === 'aria-pressed' ? 'true' : 'false');
  }
});

for (const width of [390, 1280]) test(`the action that keeps a word is called Save, and mLearn has what it kept, at ${width}px @inspector @reader @material`, async ({ page, nativeCore }, info) => {
  await page.setViewportSize({ width, height: 844 });
  await installPackage(page, 'English');
  const footer = page.getByTestId('inspector-footer');
  const text = await read(page, nativeCore, info, english, 'The bridge is quiet.\n');
  await text.getByRole('button', { name: /^bridge: / }).click();
  const save = footer.getByRole('button', { name: 'Save bridge', exact: true });
  await expect(save).toHaveText('Save');
  await footer.getByRole('button', { name: 'More actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Edit before capture', exact: true }).click();
  const editor = page.getByRole('dialog', { name: 'Save', exact: true });
  await expect(editor.getByTestId('material-phrase')).toHaveValue('bridge');
  await page.keyboard.press('Escape');
  await save.click();
  await expect(footer.getByRole('button', { name: 'mLearn', exact: true })).toHaveText('mLearn');
  await expect(save).toHaveCount(0);
});

/** What makes a control look like one: a fill, a sheen, an outline or a shadow of its own. */
const shapeOf = (target: Locator) => target.evaluate(node => [node, ...node.querySelectorAll('*')].flatMap(part => {
  const { backgroundColor, backgroundImage, borderTopWidth, boxShadow } = getComputedStyle(part);
  return [backgroundColor === 'rgba(0, 0, 0, 0)' ? '' : backgroundColor, backgroundImage === 'none' ? '' : backgroundImage,
    borderTopWidth === '0px' ? '' : borderTopWidth, boxShadow === 'none' ? '' : boxShadow].filter(Boolean);
}));

for (const [width, language, packageId, line, word] of [[390, 'English', english, 'The bridge is quiet.', 'bridge'], [1280, 'English', english, 'The bridge is quiet.', 'bridge'],
  [390, 'Japanese', japanese, '橋を見る。', '橋'], [1280, 'Japanese', japanese, '橋を見る。', '橋'],
  [390, 'Deutsch', german.package, 'Straßenbahnhaltestelle', 'Straßenbahnhaltestelle'], [1280, 'Deutsch', german.package, 'Straßenbahnhaltestelle', 'Straßenbahnhaltestelle']] as const)
  test(`the state of a word is a label and never has the shape of a button, for ${language} at ${width}px @inspector @reader @knowledge`, async ({ page, nativeCore }, info) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height: 844 });
    if (packageId === german.package) await nativeCore.offerStandIn(german);
    await installPackage(page, language);
    const text = await read(page, nativeCore, info, packageId, `${line}\n`);
    await text.getByRole('button', { name: new RegExp(`^${word}: `) }).click();
    const known = page.getByTestId('inspector-footer').getByRole('button', { name: 'Known', exact: true });
    // The action is one word behind an arrow, on a surface that can be pressed.
    await expect(known).toHaveText('Known');
    await expect(known.locator('svg path')).toHaveAttribute('d', /^M5 12h14/);
    expect(await shapeOf(known)).not.toEqual([]);
    await expect(known).toHaveAttribute('aria-pressed', 'false');
    const look = () => known.evaluate(node => [node, ...node.querySelectorAll('*')].map(part => { const { color, backgroundColor, backgroundImage, borderColor, boxShadow, width, height } = getComputedStyle(part);
      return [color, backgroundColor, backgroundImage, borderColor, boxShadow, width, height]; }));
    // Resting, with neither the pointer nor the focus on it.
    const rest = async () => { await page.mouse.move(0, 0); await known.evaluate(node => (node as HTMLElement).blur()); };
    await rest();
    const before = await look();
    await known.click();
    const state = page.getByTestId('knowledge-state');
    await expect(state).toHaveText('Known');
    expect(await shapeOf(state)).toEqual([]);
    // The action never looks like the state. That a press now takes it back is said by its hint.
    await expect(known).toHaveAttribute('aria-pressed', 'true');
    await rest();
    await expect.poll(look).toEqual(before);
    await known.hover();
    await expect(page.getByTestId('tooltip')).toContainText('Takes back that you know');
    await known.click();
    await expect(state).toHaveCount(0);
    await expect(known).toHaveAttribute('aria-pressed', 'false');
  });

test('a saved word shows its card, and the store that holds it, from the footer @inspector @material @reader @m16', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  const anki = await fakeAnki();
  try {
    const client = clientOf(nativeCore);
    await installPackage(page, 'English');
    const inspector = page.getByTestId('inspector-panel');
    const footer = page.getByTestId('inspector-footer');
    const card = footer.getByRole('button', { name: 'mLearn', exact: true });
    const stored = footer.getByRole('button', { name: 'Anki', exact: true });
    const panel = inspector.getByTestId('inspector-saved');
    const text = await read(page, nativeCore, info, english, 'The bridge is quiet.\n');
    await text.getByRole('button', { name: /^bridge: / }).click();
    await footer.getByRole('button', { name: 'Save bridge', exact: true }).click();

    // The card takes the place of Save. mLearn plans no dates, so it shows none.
    await expect(card).toBeVisible();
    await expect(footer.getByText('Save', { exact: true })).toHaveCount(0);
    await expect(stored).toHaveCount(0);
    await card.focus();
    await page.keyboard.press('Enter');
    await expect(card).toHaveAttribute('aria-expanded', 'true');
    await expect(panel.getByTestId('card-word')).toHaveText('bridge');
    await expect(panel.getByTestId('card-meaning')).toContainText('a structure');
    await expect(panel.getByTestId('card-interval')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(panel).toHaveCount(0);
    await expect(card).toBeFocused();
    await expect(inspector).toBeVisible();
    await closeInspector(page);

    // After it was sent to a connected store, that store has its own pill, by its own name.
    const settings = await client.ankiSettings();
    const { revision: _, ...form } = settings;
    await client.saveAnkiSettings(settings, { ...form, endpoint: anki.url, deck: 'Vocabulary', noteType: 'Basic' });
    expect((await client.sendToAnki(null)).sent.sent).toBe(1);
    await text.getByRole('button', { name: /^bridge: / }).click();
    await expect(card).toBeVisible();
    const pressedAt = await stored.boundingBox();
    await stored.click();
    await expect(panel.getByTestId('card-word')).toHaveText('bridge');
    await expect(stored).toHaveAttribute('aria-expanded', 'true');
    // The card stands over the pill that opened it, inside the Inspector.
    const offCentre = (pill: Locator) => async () => {
      const [shown, opener, frame] = await Promise.all([panel.boundingBox(), pill.boundingBox(), inspector.boundingBox()]);
      if (!shown || !opener || !frame) throw new Error('The card, its pill or the Inspector is not laid out');
      if (shown.x < frame.x || shown.x + shown.width > frame.x + frame.width) return Infinity;
      return Math.abs(shown.x + shown.width / 2 - opener.x - opener.width / 2);
    };
    await expect.poll(offCentre(stored), 'the card of the store stands over its pill').toBeLessThanOrEqual(2);
    // The card lies over the entry, so the pill stays under the pointer that pressed it.
    await page.mouse.move(0, 0);
    await expect.poll(() => stored.boundingBox(), 'the pressed pill stays').toEqual(pressedAt);
    // Nothing was reviewed over there yet, so there is nothing to tell.
    await expect(panel.getByTestId('card-interval')).toHaveCount(0);
    await page.keyboard.press('Escape');
    await closeInspector(page);

    // Once the card was answered over there and its review came back, the panel says what that review tells.
    anki.answerSent(149);
    const pulled = await client.pullAnki(0);
    if (!pulled.source) throw new Error('The notes of the running Anki were not read');
    const basic = (await client.importedSets(pulled.source)).sets.find(set => set.name === 'Basic');
    if (!basic) throw new Error('The note type is missing');
    await client.setUpImported(pulled.source, basic, { language: { packageId: english, name: 'English' }, leftOut: false,
      columns: { word: 'Front', reading: null, meaning: 'Back', sound: null, sentence: null, picture: null } });
    await client.importRows(pulled.source, 0);
    await text.getByRole('button', { name: /^bridge: / }).click();
    await stored.click();
    await expect(panel.getByTestId('card-interval')).toHaveText('149d');
    await expect(panel.getByText('Anki schedule', { exact: true })).toBeVisible();
    await page.mouse.move(0, 0);
    await expect.poll(() => stored.boundingBox(), 'the pressed pill stays under a longer card').toEqual(pressedAt);
    await stored.click();
    // On a narrow window the footer is one row, and the card without a pill of its own is in More.
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(card).toHaveCount(0);
    const buttons = await footer.getByRole('button').all();
    const boxes = await Promise.all(buttons.map(button => button.boundingBox()));
    expect(new Set(boxes.map(box => Math.round(box!.y))).size, 'one row').toBe(1);
    for (const box of boxes) expect(Math.min(box!.width, box!.height)).toBeGreaterThanOrEqual(44);
    await footer.getByRole('button', { name: 'More actions', exact: true }).click();
    // Nothing of the entry shows through the menu, as with the card.
    const veil = (surface: Locator) => surface.evaluate(node => getComputedStyle(node).backdropFilter);
    expect(await veil(page.getByTestId('menu-surface'))).toMatch(/blur/);
    await page.getByRole('menuitem', { name: 'mLearn', exact: true }).click();
    await expect(panel.getByRole('button', { name: 'Open saved bridge', exact: true })).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(footer.getByRole('button', { name: 'More actions', exact: true })).toBeFocused();
    await page.setViewportSize({ width: 1080, height: 900 });
    await stored.click();
    // One panel shows at a time; the other pill replaces it.
    await card.click();
    await expect(panel).toHaveCount(1);
    await expect(stored).toHaveAttribute('aria-expanded', 'false');
    await panel.getByRole('button', { name: 'Open saved bridge', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'Edit Material', exact: true })).toBeVisible();
  } finally { await anki.close(); }
});

test('what Inspect opens is in view at once, also from the end of the senses, and the button stays @inspector @reader', async ({ page, nativeCore }, info) => {
  await installPackage(page, 'English');
  const text = await read(page, nativeCore, info, english, 'The bridge is quiet.\n');
  const inspector = page.getByTestId('inspector-panel'), body = page.getByTestId('inspector-body');
  const inspect = inspector.getByRole('button', { name: 'Inspect', exact: true });
  const opened = ['Related'].map(name => inspector.getByRole('button', { name, exact: true }));
  for (const viewport of [{ width: 1280, height: 800 }, { width: 390, height: 844 }]) {
    await page.setViewportSize(viewport);
    await text.getByRole('button', { name: /^bridge: / }).click();
    await expect(inspector.getByRole('button', { name: /^Sense 2: / })).toBeAttached();
    for (const from of ['the top', 'the end']) {
      if (from === 'the end') await body.evaluate(node => { node.scrollTop = node.scrollHeight; });
      const place = await inspect.boundingBox();
      await inspect.click();
      for (const row of opened) await expect(row, `${viewport.width}, from ${from}`).toBeInViewport({ ratio: 1 });
      expect(await inspect.boundingBox()).toEqual(place);
      await inspect.click();
      for (const row of opened) await expect(row).toHaveCount(0);
    }
    await closeInspector(page);
  }
});

for (const width of [390, 1280])
  test(`a text in another language is told as that, at ${width}px @inspector @reader`, async ({ page, nativeCore }, info) => {
    await page.setViewportSize({ width, height: 844 });
    await installPackage(page, 'English');
    await read(page, nativeCore, info, english, '日本語の字幕です。\n');
    await expect(page.getByRole('alert')).toHaveText('This text isn’t in the language you chose (English). Choose another text, or the language it is in.');
    // The same text never becomes English, so nobody is invited to try again.
    await expect(page.getByRole('button', { name: /retry/i })).toHaveCount(0);
  });

test('a word whose language could not be read says so, and Retry brings Known back @inspector @reader', async ({ page, nativeCore }, info) => {
  await installPackage(page, 'English');
  const text = await read(page, nativeCore, info, english, 'The bridge is quiet.\n');
  const word = text.getByRole('button', { name: /^bridge: / });
  await expect(word).toBeVisible();
  const failing = (route: Route) => route.request().postData()?.includes('describe_language')
    ? route.fulfill({ status: 500, json: { error: { type: 'error', failure: { kind: 'bug', number: 7 } } } }) : route.fallback();
  await page.route('**/invoke', failing);
  await word.click();
  const inspector = page.getByTestId('inspector-panel');
  const known = inspector.getByRole('button', { name: 'Known', exact: true });
  await expect(inspector.getByRole('alert')).toHaveText('Knowledge couldn’t be loaded.');
  await expect(known).toBeDisabled();
  await page.unroute('**/invoke', failing);
  await inspector.getByRole('button', { name: 'Retry loading Knowledge', exact: true }).click();
  await expect(known).toBeEnabled();
  await expect(inspector.getByRole('alert')).toHaveCount(0);
});
