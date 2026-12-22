import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { expect, test } from './journeys/fixture';

// Real Rust runtime and SQLite profile: 24 answered practice sessions, one a month in 2021-2022.
test('Progress lists answer history page by page and says when answers became summaries @knowledge', async ({ page, nativeCore }) => {
  await nativeCore.invoke('seed_review_history', {});
  await page.goto('/knowledge');
  await page.getByRole('button', { name: 'Progress', exact: true }).click();
  const totals = page.getByTestId('progress-totals');
  await expect(totals.getByLabel('24 answers', { exact: true })).toBeVisible();
  await expect(totals.getByLabel('50% fluent', { exact: true })).toBeVisible();
  const entries = page.getByTestId('progress-entry');
  await expect(entries).toHaveCount(16);
  const discarded = page.getByText('Individual answers are no longer kept', { exact: false });
  await expect(discarded).toHaveCount(0);
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(entries).toHaveCount(8);
  await expect(page.getByRole('button', { name: 'Next page', exact: true })).toBeDisabled();

  const client = createRuntimeBrowserClient(nativeCore);
  const command = client.prepareHistoryMaintenance(true);
  let result = await client.compactHistory(command);
  for (let pass = 0; !result.finished && pass < 25; pass++) result = await client.compactHistory(command);
  expect(result.finished).toBe(true);

  await page.reload();
  await expect(totals.getByLabel('24 answers', { exact: true })).toBeVisible();
  await expect(entries).toHaveCount(16);
  await expect(entries.first()).toContainText('Weekly summary');
  await expect(discarded).toBeVisible();
});

test('Storage and history lists budgeted categories and compacts history in place @settings', async ({ page, nativeCore }) => {
  await nativeCore.invoke('seed_review_history', {});
  await page.goto('/settings?section=storage');
  await expect(page.getByText('Recent answers', { exact: true })).toBeVisible();
  await expect(page.getByText(/ of 64 MB$/).first()).toBeVisible();
  await page.getByRole('button', { name: 'Compact history', exact: true }).click();
  await expect(page.getByTestId('history-compaction')).toHaveText('History compacted');
  const client = createRuntimeBrowserClient(nativeCore);
  const after = await client.progress({ scope: null, capability: null, after: null });
  expect(after.attempts).toBe(24);
  expect(after.items.every(item => item.period.kind === 'summary')).toBe(true);
});
