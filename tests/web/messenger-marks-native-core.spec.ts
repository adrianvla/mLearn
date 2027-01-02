/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { expect, test } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { attachNativeCore, installPackage, type NativeCore } from './journeys/fixture';
import { coveredByStars } from './level-stars';

const reply = 'あれ？「テスト」って…何かのテストの話ですか？それとも、ただ試しに送ってみた感じですか？あ、なるほど！じゃあ、ちゃんと届いてますよ。私は森春香です。何か話したいこと、ありますか？';

test('an analyzed message keeps its words on one line, and its level stars clear of letters, readings and each other @messenger', async ({ page }, info) => {
  test.setTimeout(90_000);
  const native = await startRuntimeBrowserQa({ profile: info.outputPath('marks'), responseText: reply }) as NativeCore;
  try {
    const client = createRuntimeClient({ commandId: randomUUID, execute: request => native.invoke('runtime_execute', { request }) });
    await attachNativeCore(page, native);
    await installPackage(page, /Japanese/);
    await client.showWordMark('messenger', 'level', true);
    const settings = await client.conversationProvider();
    await client.saveConversationProvider(client.prepareConversationProvider(settings.revision, `${native.url}/v1`, 'fixture-local'));
    const person = await client.saveCharacter(client.prepareCharacter(
      { name: 'Partner', description: 'Answers briefly.', voice: '', archived: false, picture: null }));
    const chat = await client.createConversation(client.prepareConversation(
      { kind: 'direct', title: 'Partner', purpose: '', packageId: 'org.mlearn.japanese', participants: [person.id] }));
    await page.goto(`/messenger?id=${chat.id}`);
    const composer = page.getByRole('textbox', { name: 'Message', exact: true });
    await composer.fill('テスト');
    await composer.press('Enter');
    const analysis = page.getByRole('button', { name: 'Show analysis', exact: true });
    await expect(analysis).toBeEnabled({ timeout: 30_000 });
    await analysis.click();
    const text = page.getByTestId('annotated-text');
    // 森 is a word of the dictionary, the name 春香 beside it is not.
    await expect(text.locator('[data-level-stars]').first()).toBeVisible();
    const middle = (letter: string) => text.evaluate((root, wanted) => {
      const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
      for (let node = walker.nextNode(); node; node = walker.nextNode()) {
        const at = node.textContent?.indexOf(wanted) ?? -1;
        if (at < 0) continue;
        const range = document.createRange();
        range.setStart(node, at); range.setEnd(node, at + 1);
        const rect = range.getBoundingClientRect();
        return (rect.top + rect.bottom) / 2;
      }
      throw new Error(`${wanted} is not shown`);
    }, letter);
    expect(Math.abs(await middle('春') - await middle('森'))).toBeLessThanOrEqual(1);
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 844 });
      // The message has its narrow width only once the chat list has left.
      await expect(page.getByTestId('conversation-search')).toHaveCount(width === 390 ? 0 : 1);
      await expect(text.locator('[data-level-stars]').first()).toBeVisible();
      await expect.poll(async () => (await coveredByStars(text)).found, { message: `${width}px` }).toEqual([]);
      const result = await coveredByStars(text);
      expect(result.stars).toBeGreaterThan(20);
      expect(result.measured).toBeGreaterThan(80);
    }
  } finally { await native.close(); }
});
