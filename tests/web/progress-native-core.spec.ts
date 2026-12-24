import { expect, test } from './journeys/fixture';

// Real Rust runtime and SQLite profile: 24 answered practice sessions, one a month in 2021-2022.
test('Progress lists every answer page by page @knowledge', async ({ page, nativeCore }) => {
  await nativeCore.invoke('seed_review_history', {});
  await page.goto('/knowledge');
  await page.getByRole('button', { name: 'Progress', exact: true }).click();
  const totals = page.getByTestId('progress-totals');
  await expect(totals.getByLabel('24 answers', { exact: true })).toBeVisible();
  await expect(totals.getByLabel('50% correct', { exact: true })).toBeVisible();
  const entries = page.getByTestId('progress-entry');
  await expect(entries).toHaveCount(16);
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(entries).toHaveCount(8);
  await expect(page.getByRole('button', { name: 'Next page', exact: true })).toBeDisabled();

  await page.reload();
  await expect(totals.getByLabel('24 answers', { exact: true })).toBeVisible();
  await expect(entries).toHaveCount(16);
});

test('Storage lists budgeted categories and never offers to shorten the history @settings', async ({ page, nativeCore }) => {
  await nativeCore.invoke('seed_review_history', {});
  await page.goto('/settings?section=storage');
  // Answers are kept for good as part of Knowledge, which has no limit; what a Review showed has one.
  await expect(page.getByText('Your answers and what you met, what you know and when to review it', { exact: true })).toBeVisible();
  await expect(page.getByText('Review sessions', { exact: true })).toBeVisible();
  await expect(page.getByText(/ of 128 MB$/)).toHaveCount(1);
  await expect(page.getByRole('button', { name: /compact/i })).toHaveCount(0);
});
