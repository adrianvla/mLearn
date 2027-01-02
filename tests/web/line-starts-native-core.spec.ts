/// <reference types="node" />
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { test, expect, createVideo, execute, installPackage } from './journeys/fixture';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { marksAtLineStart } from './line-starts';

const japanese = 'org.mlearn.japanese';
const words = 'あれ？「テスト」って…何かのテストの話ですか？それとも、ただ試しに送ってみた感じですか？あ、なるほど！じゃあ、ちゃんと届いてますよ。私は森春香です。何か話したいこと、ありますか？';

/** The text wraps at many places while the window goes through these widths, and none of its lines begins with a mark. */
async function wrapsWell(page: Page, text: Locator, widths: readonly number[]) {
  const found: string[] = [];
  let lines = 0;
  for (const width of widths) {
    await page.setViewportSize({ width, height: 900 });
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    const result = await marksAtLineStart(text);
    lines += result.lines;
    found.push(...result.found.map(start => `${width}px: ${start}`));
  }
  expect(lines).toBeGreaterThan(widths.length);
  expect(found).toEqual([]);
}
const phone = Array.from({ length: 19 }, (_, index) => 330 + index * 7);
const wide = Array.from({ length: 19 }, (_, index) => 800 + index * 31);

test('no line of an analyzed page or subtitle begins with a closing mark @reader @watch', async ({ page, nativeCore }) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-line-starts-'));
  try {
    await installPackage(page, /Japanese/);
    const book = path.join(directory, 'Letters.txt');
    await writeFile(book, words);
    const client = createRuntimeBrowserClient(nativeCore);
    await client.showWordMark('reader', 'level', true);
    const { source } = await client.openDocument(book, japanese);
    await page.goto(`/reader?id=${source.id}`);
    const text = page.getByRole('document', { name: 'Document text', includeHidden: true });
    await expect(text.locator('[data-level-stars]').first()).toBeVisible();
    await wrapsWell(page, text, [...phone, ...wide]);

    const video = path.join(directory, 'Harbour.webm');
    const subtitles = path.join(directory, 'Harbour.srt');
    await createVideo(video);
    await writeFile(subtitles, `1\n00:00:00,000 --> 00:01:00,000\n${words}\n`);
    const opened = await execute(nativeCore, { type: 'open_source', path: video, packageId: japanese });
    const sourceId = opened.window.source.id;
    await execute(nativeCore, { type: 'attach_subtitles', sourceId, path: subtitles });
    await page.goto(`/watch?id=${encodeURIComponent(sourceId)}`);
    const subtitle = page.getByTestId('subtitle-window').getByTestId('annotated-text');
    await expect(subtitle.locator('[data-level-stars]').first()).toBeVisible();
    await wrapsWell(page, subtitle, [...phone, ...wide]);
  } finally { await rm(directory, { recursive: true, force: true }); }
});

test('no line of an analyzed message or its explained sentence begins with a closing mark @messenger @inspector', async ({ page, nativeCore }) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(30_000);
  await installPackage(page, /Japanese/);
  const client = createRuntimeBrowserClient(nativeCore);
  await client.showWordMark('messenger', 'level', true);
  const { revision } = await client.conversationProvider();
  await client.saveConversationProvider(client.prepareConversationProvider(revision, `${nativeCore.url}/v1`, 'fixture-local'));
  const person = await client.saveCharacter(client.prepareCharacter(
    { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
  const chat = await client.createConversation(client.prepareConversation(
    { kind: 'direct', title: 'Partner', purpose: '', packageId: japanese, participants: [person.id] }));
  nativeCore.providerText(words);
  await page.goto(`/messenger?id=${chat.id}`);
  const composer = page.getByRole('textbox', { name: 'Message', exact: true });
  await composer.fill('テスト');
  await composer.press('Enter');
  const analysis = page.getByRole('button', { name: 'Show analysis', exact: true });
  await expect(analysis).toBeEnabled();
  await analysis.click();
  const message = page.getByTestId('conversation-history').getByTestId('annotated-text');
  await expect(message.locator('[data-level-stars]').first()).toBeVisible();
  await wrapsWell(page, message, [...phone, ...wide]);

  await page.setViewportSize({ width: 1280, height: 900 });
  await page.getByRole('button', { name: 'Message actions', exact: true }).last().click();
  await page.getByRole('dialog', { name: 'Message', exact: true }).getByRole('button', { name: 'Explain', exact: true }).click();
  const sentence = page.getByTestId('explanation-translation').getByTestId('annotated-text');
  await expect(sentence.locator('[data-level-stars], ruby').first()).toBeVisible();
  await wrapsWell(page, sentence, wide);
});
