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

test('Vocabulary waits while the runtime is busy, says so only when that lasts, and stops asking once closed @reader', async ({ page, nativeCore }) => {
  test.setTimeout(120_000);
  const directory = await mkdtemp(path.join(tmpdir(), 'mlearn-vocabulary-busy-'));
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  let refusals = Infinity, asked = 0, refused = 0;
  /** Lets time pass until it asks again. Every wait is longer than one step, so no question is stepped over. */
  const asksAgain = (times: number) => expect.poll(async () => { await page.clock.runFor(100); return asked; }, { intervals: [20] }).toBe(times);
  try {
    await installPackage(page);
    const book = path.join(directory, 'busy.txt');
    await writeFile(book, 'The children walked home.');
    const opened = await client.openDocument(book, 'org.mlearn.english');
    await page.route(`${nativeCore.url}/invoke`, async route => {
      const request = route.request().postDataJSON()?.args?.request;
      if (typeof request !== 'string' || JSON.parse(request).type !== 'target_summaries') { await route.fallback(); return; }
      asked += 1;
      if (refusals-- > 0) {
        await route.fulfill({ json: { value: JSON.stringify({ type: 'error', code: 'busy', message: 'Native language execution is busy; retry the action' }) } });
        refused += 1;
      } else await route.fallback();
    });
    await page.goto(`/reader?id=${opened.source.id}`);
    const show = page.getByRole('button', { name: 'Show vocabulary', exact: true }), panel = page.getByTestId('reader-side-panel');
    const said = panel.getByRole('alert');
    await expect(page.getByTestId('reader-status-text')).toHaveText('Ready');
    // Time stands still, so that nothing is asked between two steps of the test.
    await page.clock.install();
    await page.clock.pauseAt(Date.now() + 60_000);

    // Closed while it waits, it asks no more.
    await show.click();
    await expect.poll(() => refused).toBe(1);
    await page.clock.runFor(100);
    await expect(said).toHaveCount(0);
    await panel.getByRole('button', { name: 'Close vocabulary', exact: true }).click();
    await expect(panel).toBeHidden();
    await page.clock.runFor(30_000);
    expect(asked).toBe(1);

    // It says so once it has asked six times.
    asked = 0;
    await show.click();
    for (let times = 1; times <= 6; times += 1) {
      await expect(said).toHaveCount(0);
      await asksAgain(times);
    }
    await expect(said).toContainText('mLearn is finishing another task. Try again in a moment.');
    await page.clock.runFor(30_000);
    expect(asked).toBe(6);

    // A runtime that is free again in time is never called busy.
    refusals = 2; asked = 0;
    await panel.getByRole('button', { name: 'Retry dictionary entries', exact: true }).click();
    for (const times of [1, 2, 3]) {
      await asksAgain(times);
      await expect(said).toHaveCount(0);
    }
    await expect(panel).toContainText('a young person of either sex');
    await expect(said).toHaveCount(0);
    expect(asked).toBe(3);
  } finally {
    await rm(directory, { recursive: true, force: true });
  }
});
