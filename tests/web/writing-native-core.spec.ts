/// <reference types="node" />
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { Page } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { createVideo, expect, installPackage, test, type NativeCore } from './journeys/fixture';

// Invented for this test: traditional shapes, which no system draws unless it is told to.
const south = 'example.south', writing = 'zh-Hant';
const sentence = '直骨令海。';
const language = { package: south, name: 'south', label: 'South · 南', writing, words: [['直', 'straight'], ['骨', 'bone'], ['令', 'order'], ['海', 'sea']] };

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
    await expect.poll(() => events(nativeCore, 'met/1').map(met => met.at).sort()).toEqual(expect.arrayContaining(['reader', 'watch']));
    expect(new Set(events(nativeCore, 'met/1').map(met => met.writing))).toEqual(new Set([writing]));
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
    await expect.poll(() => events(nativeCore, 'met/1').length).toBe(1);
    expect('writing' in events(nativeCore, 'met/1')[0]).toBe(false);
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
    const book = path.join(directory, 'book.txt');
    await writeFile(book, sentence);
    const { source } = await createRuntimeBrowserClient(nativeCore).openDocument(book, south);
    await page.goto(`/reader?id=${source.id}`);
    await expect(page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^骨: / })).toBeVisible();
    await expect(page.getByTestId('writing-notice')).toHaveText('On this device, some characters may have the shapes of another language.');
    await page.getByRole('document', { name: 'Document text' }).getByRole('button', { name: /^骨: / }).click();
    await expect(page.getByTestId('inspector-panel').getByTestId('writing-notice')).toBeVisible();
    await page.goto('/');
    // Once for the whole screen, although the title stands there twice.
    await expect(page.getByTestId('learning-next-action').getByText('book')).toBeVisible();
    await expect(page.getByTestId('writing-notice')).toHaveCount(1);
    await expect.poll(() => events(nativeCore, 'met/1').length).toBeGreaterThan(0);
    expect(events(nativeCore, 'met/1').some(met => 'writing' in met)).toBe(false);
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
