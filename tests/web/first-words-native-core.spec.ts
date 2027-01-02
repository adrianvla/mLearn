/// <reference types="node" />
import { writeFile } from 'node:fs/promises';
import { test, expect } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { attachRuntimeBrowserQa, startRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { closeInspector } from './inspector-knowledge';
import { englishCatalog } from './native-profiles';

for (const width of [390, 1280])
  test(`Word Sync begins with words people meet, and Review then asks what was saved, at ${width}px @review @knowledge`, async ({ page }, info) => {
    test.setTimeout(300_000);
    page.setDefaultTimeout(30_000);
    await page.setViewportSize({ width, height: 844 });
    const packageId = 'org.mlearn.english';
    const backend = await startRuntimeBrowserQa({ profile: info.outputPath('first-words-profile'), template: englishCatalog() });
    const client = createRuntimeBrowserClient(backend);
    try {
      await client.availablePackages();
      await attachRuntimeBrowserQa(page, backend.url);
      await page.goto(`/review?activity=word_sync&packageId=${packageId}`);
      await expect(page.getByRole('combobox', { name: /^What to check:? ?Meaning/ })).toBeVisible();
      await page.getByRole('button', { name: 'Start Word Sync', exact: true }).click();
      const synced: { readonly item: string; readonly cue: string }[] = [];
      for (let turn = 0; turn < 8; turn++) {
        await expect(page.getByTestId('review-cue')).toBeVisible();
        const session = (await client.reviewSessions()).find(one => one.state === 'active');
        const encounter = session?.encounter;
        if (!session || !encounter || !('itemId' in encounter)) throw new Error('Word Sync asks nothing');
        synced.push({ item: encounter.itemId, cue: encounter.cue });
        if (!turn) await page.screenshot({ path: info.outputPath(`10-sync-${width}.png`) });
        await page.getByRole('button', { name: 'Reveal', exact: true }).click();
        // Two of them are missed.
        await page.getByRole('button', { name: turn < 2 ? /^(All )?Missed$/ : /^(All )?Fluent$/ }).first().click();
        await expect.poll(async () => {
          const now = await client.reviewSession(session.id);
          return now.state === 'complete' || now.encounter !== null && now.encounter.id !== encounter.id;
        }).toBe(true);
      }
      await info.attach('words', { body: JSON.stringify(synced, null, 2), contentType: 'application/json' });
      // Common words, and none of the oddities the alphabet starts with.
      for (const { cue } of synced) expect(cue, 'a word of letters').toMatch(/^[A-Za-z]/);

      // Then a word is looked up and saved.
      const file = info.outputPath('lesson.txt');
      await writeFile(file, 'harbour\n');
      await page.goto(`/reader?id=${(await client.openDocument(file, packageId)).source.id}`);
      await page.getByTestId('reader-document-ready').getByRole('button', { name: /^harbour: / }).click();
      await page.getByTestId('inspector-footer').getByRole('button', { name: /^Save / }).click();
      await expect(page.getByTestId('inspector-footer').getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
      await closeInspector(page);

      // Review begins with that word. What was missed in Word Sync comes after it, and what was answered well not at all.
      await page.goto('/review');
      await page.getByRole('button', { name: 'Start Review', exact: true }).click();
      const asked: string[] = [];
      for (let turn = 0; turn < 3; turn++) {
        await expect(page.getByTestId('review-cue')).toBeVisible();
        const session = (await client.reviewSessions()).find(one => one.state === 'active' && one.mode.kind === 'continuous');
        const encounter = session?.encounter;
        if (!session || !encounter) throw new Error(`Nothing is asked after ${asked.join(', ')}`);
        asked.push('itemId' in encounter ? encounter.itemId : 'saved');
        if (!turn) await page.screenshot({ path: info.outputPath(`10-review-${width}.png`) });
        await page.getByRole('button', { name: 'Reveal', exact: true }).click();
        await page.getByRole('button', { name: /^(All )?Fluent$/ }).first().click();
        await expect.poll(async () => {
          const now = await client.reviewSession(session.id);
          return now.state === 'complete' || now.encounter !== null && now.encounter.id !== encounter.id;
        }).toBe(true);
      }
      expect(asked[0]).toBe('saved');
      expect(asked.slice(1).sort()).toEqual(synced.slice(0, 2).map(one => one.item).sort());
      await expect(page.getByText('There is nothing more to review right now.', { exact: true })).toBeVisible();

      // Word Sync, asked as its screen asks, offers nothing of this again. The saved word would come first.
      const ability = (await client.describeLanguage(packageId)).catalog!.wordSyncAbilities![0]!;
      const offered = await client.wordSyncCandidates({ packageId, ability, limit: 8,
        filter: { kind: 'all', filters: [{ kind: 'text', text: '' }, { kind: 'all', filters: [] }] } });
      expect(offered).toHaveLength(8);
      for (const { item } of [...synced, { item: 'wordnet:harbour' }]) expect(offered.map(one => one.itemId)).not.toContain(item);

      // The list shows what was said about the meaning, which is its first ability.
      await page.goto(`/knowledge?packageId=${packageId}`);
      const word = synced[2]!;
      await page.getByRole('searchbox').or(page.getByRole('textbox', { name: /Search/ })).first().fill(word.cue);
      await page.keyboard.press('Enter');
      await expect(page.getByTestId(`knowledge-item-${word.item}`).getByText('Known', { exact: true })).toBeVisible();
      await page.screenshot({ path: info.outputPath(`10-list-${width}.png`) });
    } finally {
      await page.unrouteAll({ behavior: 'ignoreErrors' });
      await backend.close();
    }
  });
