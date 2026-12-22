/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import path from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './journeys/fixture';

// An ordinary book paragraph is analysed passage by passage on the real runtime. Every
// passage stays inside the package's fuel and the Knowledge batch, so its words are looked
// up instead of the page reporting a lookup failure.
test('words of an ordinary book paragraph are looked up on the real runtime @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  await page.setViewportSize({ width: 1280, height: 900 });
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  await installPackage(page);
  const opened = await client.openDocument(path.resolve('tests/fixtures/reader/war-and-peace-pg2600.epub'), 'org.mlearn.english');

  await page.goto(`/reader?id=${opened.source.id}`);
  const text = page.getByRole('document', { name: 'Document text' });
  // Words from the start and the end of a 442-byte paragraph: two passages, several spans each.
  await expect(text.getByRole('button', { name: /^anywhere: / }).first()).toBeVisible();
  await expect(text.getByRole('button', { name: /^restrictions: / }).first()).toBeVisible();
  await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
  await expect(page.getByTestId('reader-status-notice')).toHaveCount(0);
});
