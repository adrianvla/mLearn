/// <reference types="node" />
import { randomUUID } from 'node:crypto';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import type { Request } from '@playwright/test';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './journeys/fixture';

// Dictionary lookups and document analysis share one native language guest, which refuses a lookup
// while analysis holds it. On a cold launch the Reader analyses each visible passage in turn, so the
// Vocabulary panel must defer its first meanings until that settles instead of showing a busy Retry.
test('Reader Vocabulary loads its meanings on a cold launch without Retry @reader', async ({ page, nativeCore }) => {
  test.setTimeout(180_000);
  page.setDefaultTimeout(30_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-vocabulary-launch-'));
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    await installPackage(page);
    const book = path.join(directory, 'launch.txt');
    await writeFile(book, Array.from({ length: 6 }, (_, index) =>
      `Paragraph ${index + 1}. The children walked to the harbour while the morning light moved across the water.`).join('\n\n'));
    const opened = await client.openDocument(book, 'org.mlearn.english');

    await nativeCore.crashRestart();
    const timeline: { type: string; done: boolean; request: Request }[] = [];
    const typeOf = (request: Request) => {
      if (request.method() !== 'POST' || !request.url().endsWith('/invoke')) return null;
      const raw = request.postDataJSON()?.args?.request;
      return typeof raw === 'string' ? JSON.parse(raw).type as string : null;
    };
    const overlaps: string[] = [];
    page.on('request', request => {
      const type = typeOf(request);
      if (type === 'target_summaries' && timeline.some(item => item.type === 'analyze_document' && !item.done))
        overlaps.push('target_summaries sent while analyze_document was running');
      if (type === 'analyze_document' || type === 'target_summaries') timeline.push({ type, done: false, request });
    });
    const finish = (request: Request) => { const entry = timeline.find(item => item.request === request); if (entry) entry.done = true; };
    page.on('requestfinished', finish);
    page.on('requestfailed', finish);

    await page.goto(`/reader?id=${opened.source.id}`);
    await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
    const panel = page.getByTestId('reader-side-panel');
    await expect(panel).toContainText('a young person of either sex');
    await expect(panel).not.toContainText('finishing another task');
    await expect(panel.getByRole('button', { name: 'Retry dictionary entries', exact: true })).toHaveCount(0);
    expect(timeline.filter(item => item.type === 'analyze_document').length).toBeGreaterThan(1);
    expect(overlaps).toEqual([]);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
