/// <reference types="node" />
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { selectionAction } from './collection-actions';
import { pickThrough, zip } from './journeys/anki';
import { createVideo, expect, installPackage, test, type NativeCore } from './journeys/fixture';

// Invented for this test: traditional shapes, which no system draws unless it is told to.
const south = 'example.south', writing = 'zh-Hant';
const sentence = '直骨令海。';
const language = { package: south, name: 'south', label: 'South · 南', writing, words: [['直', 'straight'], ['骨', 'bone'], ['令', 'order'], ['海', 'sea']] };
const north = { ...language, package: 'example.north', name: 'north', label: 'North · 北', writing: 'zh-Hans' };
/** Two that name no writing: one with Latin letters, one with a name in letters nobody knows the shapes of. */
const latin = { package: 'example.latin', name: 'latin', label: 'Latin', words: [['war', 'strife'], ['peace', 'calm']] };
const bare = { package: 'example.bare', name: 'bare', label: 'Bare · 裸', words: [['wood', 'timber']] };

/** Every text on the page in East Asian letters that the browser was not told the right language of: that of the stand-in,
 * except for the name of the Japanese package, which has its own. */
const untold = (page: Page) => page.evaluate(tag => {
  const found: string[] = [];
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walk.nextNode(); node; node = walk.nextNode()) {
    const holder = node.parentElement;
    if (!holder || /^(SCRIPT|STYLE)$/.test(holder.tagName) || !/[\u2E80-\u9FFF]/.test(node.textContent ?? '')) continue;
    const own = node.textContent?.includes('日本語') ? 'ja' : tag;
    if (holder.closest('[lang]')?.getAttribute('lang') !== own) found.push(`${node.textContent} in ${holder.outerHTML.slice(0, 160)}`);
  }
  for (const field of document.querySelectorAll<HTMLInputElement>('input,textarea'))
    if (/[\u2E80-\u9FFF]/.test(field.value) && field.closest('[lang]')?.getAttribute('lang') !== tag) found.push(`field ${field.value}`);
  return found;
}, writing);
async function told(page: Page, where: string) {
  await expect.poll(() => untold(page), { message: where }).toEqual([]);
  // The check itself saw something.
  expect(await page.locator(`[lang="${writing}"]`).count(), where).toBeGreaterThan(0);
}
/** Every writing that the texts with this letter are given on the page. */
const writingsOf = (page: Page, letter: string) => page.evaluate(sought => {
  const found = new Set<string>();
  const walk = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walk.nextNode(); node; node = walk.nextNode()) if (node.textContent?.includes(sought) && node.parentElement)
    found.add(node.parentElement.closest('body [lang]')?.getAttribute('lang') ?? 'nothing claimed');
  return [...found];
}, letter);
async function given(page: Page, letter: string, expected: string, where: string) {
  await expect.poll(() => writingsOf(page, letter), { message: `${letter} in ${where}` }).toEqual([expected]);
}
const requested = (route: { postDataJSON(): any }) => {
  const request = route.postDataJSON()?.args?.request;
  return typeof request === 'string' ? JSON.parse(request) : null;
};
function events(native: NativeCore, kind: string) {
  const db = new DatabaseSync(path.join(native.profile, 'profile.sqlite3'), { readOnly: true });
  try {
    return db.prepare('SELECT body FROM event ORDER BY n').all().map(row => JSON.parse(String(row.body))).filter(event => event.k === kind);
  } finally { db.close(); }
}
async function install(page: Page, native: NativeCore) {
  await native.offerStandIn(language);
  await installPackage(page, /South/);
  await told(page, 'the list of packages');
}

test('Reader and Watch say the language of every learned text, and so does what they save @reader @watch @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    await install(page, nativeCore);
    const client = createRuntimeBrowserClient(nativeCore);
    const book = path.join(directory, '海.txt');
    await writeFile(book, Array.from({ length: 6 }, () => sentence).join('\n\n'));
    const { source } = await client.openDocument(book, south);
    await page.goto(`/reader?id=${source.id}`);
    const text = page.getByRole('document', { name: 'Document text' });
    await expect(text.getByRole('button', { name: /^骨: / }).first()).toBeVisible();
    await told(page, 'the page and its rail');
    await text.getByRole('button', { name: /^骨: / }).first().click();
    const panel = page.getByTestId('inspector-panel');
    await expect(panel.getByText('bone').first()).toBeVisible();
    await panel.getByRole('button', { name: 'Inspect', exact: true }).click();
    await told(page, 'the Inspector over the Reader');
    await page.keyboard.press('Escape');
    await expect(panel).toHaveCount(0);
    await page.getByRole('button', { name: 'View options', exact: true }).click();
    await page.getByRole('button', { name: 'Search source', exact: true }).click();
    await page.getByRole('textbox', { name: 'Search this source' }).fill('骨令');
    await page.getByRole('button', { name: 'Search', exact: true }).click();
    await expect(page.getByRole('dialog').getByRole('button', { name: /骨令/ }).first()).toBeVisible();
    await told(page, 'the search');
    await page.goto('/');
    await expect(page.getByText('海', { exact: false }).first()).toBeVisible();
    await told(page, 'Home');

    const video = path.join(directory, '門.webm'), subtitles = path.join(directory, 'lines.srt');
    await createVideo(video);
    await writeFile(subtitles, `1\n00:00:00,000 --> 00:01:00,000\n${sentence}\n`);
    const opened = await client.openSource(video, south);
    await client.attachSubtitles(opened.source.id, subtitles);
    // The system says only after the film is there whether it has a font for this language.
    const font = Promise.withResolvers<{ state: 'by_language' }>();
    nativeCore.setWritingFont(font.promise);
    await page.goto(`/watch?id=${encodeURIComponent(opened.source.id)}`);
    const word = page.getByTestId('subtitle-window').getByRole('button', { name: /^令: / });
    await expect(word).toBeVisible();
    await told(page, 'the subtitle');
    const answered = page.waitForResponse(response => response.request().postData()?.includes('writing_font') ?? false);
    font.resolve({ state: 'by_language' });
    await answered;
    await page.evaluate(() => new Promise(drawn => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    await word.click();
    await expect(panel.getByText('order').first()).toBeVisible();
    await told(page, 'the Inspector over the film');
    await page.keyboard.press('Escape');
    await page.goto('/');
    await expect.poll(() => events(nativeCore, 'meeting/1').map(met => met.environment).sort()).toEqual(expect.arrayContaining(['reader', 'watch']));
    expect(new Set(events(nativeCore, 'meeting/1').map(met => met.writing))).toEqual(new Set([writing]));
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('Vocabulary, Material and Review say the language of every learned text, and the answer keeps it @knowledge @material @review', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  await install(page, nativeCore);
  const client = createRuntimeBrowserClient(nativeCore);
  const { item, packageRevision } = await client.lookUp({ packageId: south, expectedRevision: null, item: 'south:word/直', seen: [] });
  await client.createMaterial(client.prepareMaterial({ packageId: south, targetId: item.item, packageRevision, sense: null, phrase: '直', sound: '',
    meaning: 'straight', context: sentence, notes: '', examples: [], source: null, attachments: [] }));
  await page.goto(`/materials?packageId=${south}`);
  await expect(page.getByText(sentence)).toBeVisible();
  await told(page, 'the cards');
  await page.getByRole('button', { name: 'Edit 直' }).click();
  await expect(page.getByRole('textbox', { name: 'Phrase' })).toHaveValue('直');
  await told(page, 'the editor of a card');

  await page.goto(`/knowledge?packageId=${south}`);
  await page.getByRole('button', { name: 'Prepare Knowledge collection' }).click();
  await expect(page.getByRole('button', { name: /^骨: / })).toBeVisible();
  await told(page, 'Vocabulary');

  await page.goto('/review');
  await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  await told(page, 'the question, whichever side it shows').catch(async error => {
    // The side with the meaning holds nothing in this language yet.
    if (!await page.getByTestId('review-cue').getByText('straight').isVisible()) throw error;
    expect(await untold(page)).toEqual([]);
  });
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toBeVisible();
  await told(page, 'the solution');
  await page.getByRole('button', { name: 'Fluent', exact: true }).first().click();
  await expect.poll(() => events(nativeCore, 'answer/1').length).toBe(1);
  const [answer] = events(nativeCore, 'answer/1');
  expect(answer.cue[0].writing).toBe(answer.cue[0].v === '直' ? writing : undefined);
});

test('Messenger says the language of every learned text @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  await install(page, nativeCore);
  const client = createRuntimeBrowserClient(nativeCore);
  const { revision } = await client.conversationProvider();
  await client.saveConversationProvider(client.prepareConversationProvider(revision, `${nativeCore.url}/v1`, 'fixture-local'));
  const person = await client.saveConversationContact(client.prepareConversationContact(
    { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
  const chat = await client.createConversation(client.prepareConversation(
    { kind: 'direct', title: '海', purpose: '', packageId: south, participants: [person.id] }));
  nativeCore.providerText(sentence);
  await page.goto(`/messenger?id=${chat.id}`);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('直');
  await told(page, 'the field');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true });
  await expect(analysis).toBeEnabled();
  await analysis.click();
  const word = page.getByTestId('conversation-history').getByRole('button', { name: /^骨: / });
  await expect(word).toBeVisible();
  await told(page, 'the conversation and the list');
  // An English explanation that quotes the language.
  nativeCore.providerText('Translation: The sea.\nExplanation: Here 骨 means bone, as in 「骨。」 above.\nGrammar: 直: comes first');
  await word.click();
  await page.getByRole('button', { name: 'Explain', exact: true }).click();
  const explanation = page.getByTestId('explanation-meaning');
  await expect(explanation).toContainText('above.');
  await told(page, 'the explanation');
  await expect(explanation.getByText('Here 骨 means bone')).not.toHaveAttribute('lang', writing);
});

/** Refuses to describe the stand-in as long as `refusing` is true. */
async function refuseDescription(page: Page, native: NativeCore) {
  const asked = { times: 0, refusing: true };
  await page.route(`${native.url}/invoke`, async route => {
    const request = route.request().postDataJSON()?.args?.request;
    const wanted = typeof request === 'string' ? JSON.parse(request) : null;
    if (wanted?.type !== 'describe_language' || wanted.packageId !== south) { await route.fallback(); return; }
    asked.times += 1;
    if (asked.refusing) await route.fulfill({ status: 500, json: { error: { code: 'busy', message: 'Native language execution is busy; retry the action' } } });
    else await route.fallback();
  });
  return asked;
}

test('a language that could not be read is asked for again, says so meanwhile, and the history claims no shape for that time @reader', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    await install(page, nativeCore);
    const book = path.join(directory, 'book.txt');
    await writeFile(book, sentence);
    const { source } = await createRuntimeBrowserClient(nativeCore).openDocument(book, south);
    const asked = await refuseDescription(page, nativeCore);
    await page.clock.install();
    await page.goto(`/reader?id=${source.id}`);
    const word = page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^骨: / });
    const notice = page.getByTestId('writing-notice');
    await expect(word).toBeVisible();
    await expect(notice).toBeVisible();
    // It is long in view in shapes that nobody can vouch for, and it is not asked for without end.
    for (const times of [2, 3, 4]) {
      await page.clock.fastForward(20_000);
      await expect.poll(() => asked.times).toBe(times);
    }
    await page.clock.fastForward(120_000);
    await expect(notice).toBeVisible();
    expect(asked.times).toBe(4);
    asked.refusing = false;
    // The next place that needs it asks once more, and then the text stands there in its own shapes.
    await word.click();
    await expect(page.getByTestId('inspector-panel').getByText('bone').first()).toBeVisible();
    await told(page, 'the text after the answer');
    await expect(notice).toHaveCount(0);
    await page.goto('/');
    await expect.poll(() => events(nativeCore, 'meeting/1').length).toBe(1);
    expect('writing' in events(nativeCore, 'meeting/1')[0]).toBe(false);
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('what is typed or proposed in a language is drawn in its shapes @home @plan @material @review @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  const typed = async (name: string, where: string) => {
    await page.getByRole('textbox', { name, exact: true }).fill('直骨');
    await told(page, where);
  };
  try {
    await install(page, nativeCore);
    const client = createRuntimeBrowserClient(nativeCore);
    const book = path.join(directory, '海直.txt');
    await writeFile(book, sentence);
    await client.openDocument(book, south);
    for (const place of ['/', '/plan']) {
      await page.goto(place);
      await expect(page.getByTestId('learning-next-action').getByText('海直')).toBeVisible();
      await told(page, `the next step on ${place}`);
    }
    await page.goto('/materials');
    await typed('Search Material', 'the search for cards');
    await page.goto(`/review?activity=calibration&packageId=${south}`);
    await page.getByRole('button', { name: 'Unmeasured items', exact: true }).click();
    await typed('Scope text', 'the scope of Word Sync and the line that repeats it');
    await page.goto(`/knowledge?packageId=${south}`);
    await typed('Search Knowledge', 'the search for words');
    await client.saveConversationContact(client.prepareConversationContact(
      { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
    await page.goto('/messenger');
    await page.getByRole('button', { name: 'New Thread', exact: true }).click();
    await page.getByRole('combobox', { name: /^Conversation language/ }).click();
    await page.getByRole('option', { name: /South/ }).click();
    await typed('Title', 'the title of a new thread');
    await typed('Purpose', 'the purpose of a new thread');
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('without a font for the language the app says so beside the text, and the history claims no shape @reader @home @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    nativeCore.setWritingFont({ state: 'missing' });
    await install(page, nativeCore);
    const book = path.join(directory, '海.txt');
    await writeFile(book, sentence);
    const { source } = await createRuntimeBrowserClient(nativeCore).openDocument(book, south);
    await page.goto(`/reader?id=${source.id}`);
    await expect(page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^骨: / })).toBeVisible();
    await expect(page.getByTestId('writing-notice')).toHaveText('On this device, some characters may have the shapes of another language.');
    await page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^骨: / }).click();
    await expect(page.getByTestId('inspector-panel').getByTestId('writing-notice')).toBeVisible();
    await page.goto('/');
    // Once for the whole screen, although the title stands there twice.
    await expect(page.getByTestId('learning-next-action').getByText('海')).toBeVisible();
    await expect(page.getByTestId('writing-notice')).toHaveCount(1);
    await expect.poll(() => events(nativeCore, 'meeting/1').length).toBeGreaterThan(0);
    expect(events(nativeCore, 'meeting/1').some(met => 'writing' in met)).toBe(false);
    const client = createRuntimeBrowserClient(nativeCore);
    const person = await client.saveConversationContact(client.prepareConversationContact(
      { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
    for (const title of ['海', '骨']) await client.createConversation(client.prepareConversation(
      { kind: 'thread', title, purpose: '', packageId: south, participants: [person.id] }));
    await page.goto('/messenger');
    await expect(page.getByRole('button', { name: /海/ }).first()).toBeVisible();
    await expect(page.getByTestId('writing-notice')).toHaveCount(1);
  } finally { await rm(directory, { recursive: true, force: true }); }
});

async function remove(page: Page, name: string) {
  await page.goto('/settings?section=languages');
  await page.getByRole('button', { name: new RegExp(`^Remove ${name}`) }).click();
  await page.getByRole('dialog', { name: 'Remove language package', exact: true }).getByRole('button', { name: 'Remove package', exact: true }).click();
  await expect(page.getByLabel(new RegExp(`^${name}.* installed$`))).toHaveCount(0);
}

test('Home warns of a missing font, a failed read or a removed package only if a title has letters that can be wrong, and never asks for the removed one @home', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    await install(page, nativeCore);
    for (const other of [latin, north]) { await nativeCore.offerStandIn(other); await installPackage(page, new RegExp(other.label.split(' ')[0])); }
    const client = createRuntimeBrowserClient(nativeCore);
    const add = async (title: string, text: string, packageId: string) => {
      const book = path.join(directory, `${title}.txt`);
      await writeFile(book, text);
      await client.openDocument(book, packageId);
    };
    await add('War and Peace', 'war peace', latin.package);
    await add('Anna Karenina', '直。', south);
    await remove(page, 'Latin');
    const asked: string[] = [];
    page.on('request', request => {
      const wanted = request.url() === `${nativeCore.url}/invoke` ? requested(request) : null;
      if (wanted?.type === 'describe_language') asked.push(wanted.packageId);
    });
    const notice = page.getByTestId('writing-notice');
    await page.clock.install();
    nativeCore.setWritingFont({ state: 'missing' });
    // Both are needed to know that the font is missing for this language.
    const answers = Promise.all([
      page.waitForResponse(response => !!response.request().postData()?.includes('writing_font')),
      page.waitForResponse(response => response.url() === `${nativeCore.url}/invoke`
        && requested(response.request())?.type === 'describe_language' && requested(response.request()).packageId === south),
    ]);
    await page.goto('/');
    await expect(page.getByText('Anna Karenina', { exact: true }).first()).toBeVisible();
    for (const answer of await answers) await answer.finished();
    await page.clock.fastForward(20_000);
    await expect(notice, 'a missing font and only Latin titles').toHaveCount(0);
    nativeCore.setWritingFont({ state: 'by_language' });
    const refused = await refuseDescription(page, nativeCore);
    await page.goto('/');
    await expect(page.getByText('Anna Karenina', { exact: true }).first()).toBeVisible();
    await expect.poll(() => refused.times).toBe(1);
    for (const times of [2, 3, 4]) {
      await page.clock.fastForward(20_000);
      await expect.poll(() => refused.times).toBe(times);
    }
    await expect(notice, 'a failed read and only Latin titles').toHaveCount(0);
    refused.refusing = false;
    nativeCore.setWritingFont({ state: 'missing' });
    await add('骨', sentence, south);
    await page.goto('/');
    await expect(notice, 'a missing font and a title it is needed for').toHaveCount(1);
    nativeCore.setWritingFont({ state: 'by_language' });

    await page.goto('/');
    await expect(page.getByText('War and Peace', { exact: true }).first()).toBeVisible();
    await given(page, '骨', writing, 'the title of the installed package');
    for (let wait = 0; wait < 4; wait++) await page.clock.fastForward(20_000);
    await expect(notice).toHaveCount(0);
    expect(asked).not.toContain(latin.package);

    await add('海直', '海直。', north.package);
    await remove(page, 'North');
    asked.length = 0;
    await page.goto('/');
    await given(page, '海直', 'nothing claimed', 'the title of the removed package');
    await expect(notice).toHaveCount(1);
    expect(asked).not.toContain(north.package);
  } finally { await rm(directory, { recursive: true, force: true }); }
});

/** The chosen language and two others beside it: one in another writing, one that names none. */
async function installThree(page: Page, native: NativeCore) {
  await page.setViewportSize({ width: 1280, height: 900 });
  await install(page, native);
  for (const other of [north, bare]) { await native.offerStandIn(other); await installPackage(page, new RegExp(other.label.split(' ')[0])); }
}
async function choose(page: Page, list: RegExp, option: RegExp) {
  await page.getByRole('combobox', { name: list }).click();
  await page.getByRole('option', { name: option }).click();
}
async function eachInItsOwn(page: Page, where: string) {
  await given(page, '南', writing, where);
  await given(page, '北', 'zh-Hans', where);
  await given(page, '裸', 'nothing claimed', where);
}

test('a list of languages gives each name its own shapes, and none to a package without a writing @home @plan', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  await installThree(page, nativeCore);
  await page.goto('/');
  await choose(page, /^Source language/, /South/);
  await page.getByRole('combobox', { name: /^Source language/ }).click();
  await eachInItsOwn(page, 'the list on Home');
  await page.goto(`/plan?packageId=${south}`);
  await page.getByRole('combobox', { name: /^Language/ }).click();
  await eachInItsOwn(page, 'the list on Plan');
});

for (const place of ['the bar', 'the saved selections']) {
  test(`a selection in another language keeps the shapes of its name in ${place} @knowledge @collection`, async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    page.setDefaultTimeout(30_000);
    await installThree(page, nativeCore);
    await page.goto(`/knowledge?packageId=${north.package}`);
    await page.getByRole('button', { name: 'Prepare Knowledge collection' }).click();
    await expect(page.getByRole('button', { name: /^骨: / })).toBeVisible();
    await page.getByRole('button', { name: 'Select items', exact: true }).click();
    await page.getByRole('button', { name: 'Select 骨', exact: true }).click();
    await expect(page.getByText('1 selected', { exact: true })).toBeVisible();
    await choose(page, /^Knowledge language/, /South/);
    if (place === 'the saved selections') {
      await selectionAction(page, 'Saved selections');
      await page.getByRole('combobox', { name: /^Retained selection/ }).click();
    }
    const name = place === 'the bar' ? page.getByText(north.label, { exact: true }) : page.getByRole('option', { name: /North/ }).getByText('北', { exact: true });
    await expect(name).toBeVisible();
    await expect.poll(() => name.evaluate(node => (node.querySelector('[lang]') ?? node.closest('[lang]'))?.getAttribute('lang'))).toBe('zh-Hans');
  });
}

test('the kinds of question of every language keep the shapes of its name @knowledge', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  await nativeCore.invoke('seed_review_history', {});
  await installThree(page, nativeCore);
  // Real answers of months in three languages take minutes, so the report is invented.
  await page.route(`${nativeCore.url}/invoke`, async route => {
    if (requested(route.request())?.type !== 'learning') { await route.fallback(); return; }
    const line = (packageId: string, error: number) => ({ about: 'holds', packageId, label: 'Reading', now: { value: 1, error }, before: [], tooLittle: false });
    await route.fulfill({ json: { value: JSON.stringify({ type: 'learning', report: { lines: [line(south, 0.1), line(north.package, 0.2), line(bare.package, 0.3)], pause: null } }) } });
  });
  await page.goto(`/knowledge?packageId=${south}&view=progress`);
  await choose(page, /^Knowledge language/, /^All languages$/);
  await page.getByRole('combobox', { name: /^Kind of question/ }).click();
  await expect(page.getByRole('option', { name: /North/ })).toBeVisible();
  await eachInItsOwn(page, 'the kinds of question');
});

test('the names of contacts claim no language @messenger', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  await install(page, nativeCore);
  const client = createRuntimeBrowserClient(nativeCore);
  await client.saveConversationContact(client.prepareConversationContact(
    { name: '山川', description: '', voice: '', archived: false, picture: null }));
  await page.goto('/messenger');
  await page.getByRole('button', { name: 'New Thread', exact: true }).click();
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('textbox', { name: 'Title', exact: true }).fill('直');
  await expect(dialog.getByRole('textbox', { name: 'Title', exact: true })).toHaveAttribute('lang', writing);
  await expect(dialog.getByRole('button', { name: /^山川/ })).toBeVisible();
  await given(page, '山', 'nothing claimed', 'the contacts to choose from');
  await dialog.getByRole('button', { name: /^山川/ }).click();
  await expect(dialog.getByRole('button', { name: 'Remove 山川', exact: true })).toBeVisible();
  await given(page, '山', 'nothing claimed', 'the participants');
});

test('Material says once for all cards that this device has no font @material', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  page.setDefaultTimeout(30_000);
  nativeCore.setWritingFont({ state: 'missing' });
  await install(page, nativeCore);
  const client = createRuntimeBrowserClient(nativeCore);
  for (const [phrase, meaning] of language.words.slice(0, 3)) {
    const { item, packageRevision } = await client.lookUp({ packageId: south, expectedRevision: null, item: `south:word/${phrase}`, seen: [] });
    await client.createMaterial(client.prepareMaterial({ packageId: south, targetId: item.item, packageRevision, sense: null, phrase, sound: '',
      meaning, context: '', notes: '', examples: [], source: null, attachments: [] }));
  }
  await page.goto('/materials');
  await expect(page.getByTestId(/^material-card-/)).toHaveCount(3);
  await expect(page.getByTestId('writing-notice').first()).toBeVisible();
  await expect(page.getByTestId('writing-notice')).toHaveCount(1);
});

/** Two languages that share characters, and each has one the other does not write. */
const gates = [{ ...language, words: [...language.words, ['門', 'gate']] }, { ...north, words: [...language.words, ['门', 'gate']] }] as const;
/** One note type in several decks, as Anki exports it. */
async function decksOf(directory: string, decks: Record<string, readonly (readonly [string, string])[]>) {
  const collection = path.join(directory, 'collection.anki2'), file = path.join(directory, 'Decks.apkg');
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
async function chooseFile(page: Page) {
  await page.goto('/settings?section=import');
  await page.getByRole('button', { name: 'Choose file to import', exact: true }).click();
  const list = page.getByTestId('exchange-preview');
  await expect(list.getByTestId('anki-note-type').first()).toBeVisible({ timeout: 60_000 });
  return (deck: string) => list.getByTestId('anki-note-type').filter({ hasText: deck });
}

test('the examples of a deck have the shapes of the language chosen or proposed for it, and names claim none @settings', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    await page.setViewportSize({ width: 1280, height: 900 });
    for (const one of [...gates, bare]) { await nativeCore.offerStandIn(one); await installPackage(page, new RegExp(one.label.split(' ')[0])); }
    // Only 門 or 门 tells the two languages apart, and nobody can read the last deck.
    const source = await decksOf(directory, { 卓: [['門', 'gate'], ['骨', 'bone'], ['直', 'straight']], 棚: [['门', 'gate'], ['令', 'order'], ['海', 'sea']],
      箱: [['鬱', 'gloom'], ['龜', 'turtle'], ['鹽', 'salt']] });
    await pickThrough(page, nativeCore.url, { source, destination: '' });
    const deck = await chooseFile(page);
    const languageOf = (name: string) => deck(name).getByRole('combobox', { name: /^Language of/ });
    await expect(languageOf('卓')).toHaveText(/South/);
    await expect(languageOf('棚')).toHaveText(/North/);
    await expect(deck('卓').getByTestId('anki-note-type-state')).toHaveText('Check this');
    await given(page, '門', writing, 'the deck South is proposed for');
    await given(page, '门', 'zh-Hans', 'the deck North is proposed for');
    await expect(languageOf('箱')).toHaveText('Choose a language');
    await given(page, '鬱', 'nothing claimed', 'the deck without a language');
    for (const name of ['型', '卓', '棚', '箱', '詞']) await given(page, name, 'nothing claimed', 'the names the learner gave');
    // Nobody knows the shapes of the last deck, and that is said once.
    const notice = page.getByTestId('writing-notice');
    await expect(notice).toHaveCount(1);

    await languageOf('箱').click();
    await eachInItsOwn(page, 'the list of languages');
    await page.getByRole('option', { name: /South/ }).click();
    await given(page, '鬱', writing, 'the deck South was chosen for');
    await expect(notice).toHaveCount(0);
    await choose(page, /^Language of .*卓/, /North/);
    await given(page, '門', 'zh-Hans', 'the deck whose language was changed');
    await given(page, '鬱', writing, 'the deck beside it');
    await choose(page, /^Language of .*箱/, /Another language/);
    await page.getByRole('textbox', { name: 'Name of the language' }).fill('East');
    await page.getByRole('button', { name: 'Use this language', exact: true }).click();
    await given(page, '鬱', 'nothing claimed', 'the deck in a language that only has a name');
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('the list of note types says once that this device has no font, and only for letters that can be wrong @settings', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    nativeCore.setWritingFont({ state: 'missing' });
    for (const one of [...gates, latin]) { await nativeCore.offerStandIn(one); await installPackage(page, new RegExp(one.label.split(' ')[0])); }
    const picks = { source: await decksOf(directory, { Plain: [['war', 'strife'], ['peace', 'calm'], ['war', 'fight']] }), destination: '' };
    await pickThrough(page, nativeCore.url, picks);
    const notice = page.getByTestId('writing-notice');
    let deck = await chooseFile(page);
    await expect(deck('型').getByRole('combobox', { name: /^Language of/ })).toHaveText(/Latin/);
    await expect(deck('型').getByText('war', { exact: false }).first()).toBeVisible();
    await expect(notice, 'Latin letters').toHaveCount(0);
    picks.source = await decksOf(directory, { 卓: [['門', 'gate'], ['骨', 'bone'], ['直', 'straight']], 棚: [['门', 'gate'], ['令', 'order'], ['海', 'sea']] });
    deck = await chooseFile(page);
    await expect(notice, 'two decks with letters that can be wrong').toHaveCount(1);
    // The other deck says it as soon as the one that said it is closed.
    for (const name of ['卓', '棚']) {
      await expect(notice).toHaveCount(1);
      await deck(name).getByRole('button', { name: /^Hide/ }).click();
    }
    await expect(notice, 'no example is on the screen').toHaveCount(0);
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('an imported card has the shapes of its language in Material, Vocabulary, Inspector and Review @settings @material @knowledge @inspector @review', async ({ page, nativeCore }) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-writing-'));
  try {
    for (const one of gates) { await nativeCore.offerStandIn(one); await installPackage(page, new RegExp(one.label.split(' ')[0])); }
    const source = await decksOf(directory, { 卓: [['門', 'gate']], 棚: [['门', 'gate']] });
    await pickThrough(page, nativeCore.url, { source, destination: '' });
    const deck = await chooseFile(page);
    for (const [name, label] of [['卓', /South/], ['棚', /North/]] as const) {
      const type = deck(name);
      if (!label.test(await type.getByRole('combobox', { name: /^Language of/ }).innerText())) await choose(page, new RegExp(`^Language of .*${name}`), label);
      await type.getByRole('button', { name: /is right$/ }).click();
      await expect(type.getByTestId('anki-note-type-state')).toHaveText('Ready');
    }
    await page.getByRole('button', { name: 'Import 2 notes', exact: true }).click();
    await expect(page.getByText(/^2 added/)).toBeVisible({ timeout: 60_000 });

    await page.goto('/materials');
    await expect(page.getByTestId(/^material-card-/)).toHaveCount(2);
    const cards = [['門', writing, south], ['门', 'zh-Hans', north.package]] as const;
    for (const [letter, tag] of cards) await given(page, letter, tag, 'the cards');
    // Before the Inspector: what was just looked up is not asked.
    await page.goto('/review');
    await page.getByRole('button', { name: 'Start Review', exact: true }).click();
    const seen = new Set<string>();
    while (seen.size < cards.length) {
      await page.getByRole('button', { name: 'Reveal', exact: true }).click();
      await expect(page.getByTestId('review-answer')).toBeVisible();
      const shown = await page.getByTestId('review-cue').innerText() + await page.getByTestId('review-answer').innerText();
      for (const [letter, tag] of cards) if (shown.includes(letter)) { await given(page, letter, tag, 'Review'); seen.add(letter); }
      if (seen.size === cards.length) break;
      await page.getByRole('button', { name: 'Fluent', exact: true }).first().click();
      await expect(page.getByTestId('review-answer')).toHaveCount(0);
    }
    for (const [letter, tag, packageId] of cards) {
      await page.goto(`/knowledge?packageId=${packageId}`);
      await page.getByRole('button', { name: 'Prepare Knowledge collection' }).click();
      const word = page.getByRole('button', { name: new RegExp(`^${letter}: `) });
      await expect(word).toBeVisible();
      await given(page, letter, tag, 'Vocabulary');
      await word.click();
      await expect(page.getByTestId('inspector-panel').getByText('gate').first()).toBeVisible();
      await given(page, letter, tag, 'the Inspector');
    }
  } finally { await rm(directory, { recursive: true, force: true }); }
});
