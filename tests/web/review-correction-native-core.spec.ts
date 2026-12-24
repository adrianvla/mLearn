import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { expect, installPackage, test } from './journeys/fixture';

test('going back names the answer that is kept, also after a restart @review', async ({ page, nativeCore }) => {
  test.setTimeout(60_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  const written = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial('org.mlearn.english'), phrase: 'harbour', meaning: 'invented' }));
  if (written.status !== 'saved') throw new Error('Material was not saved');
  const session = (await client.review(client.prepareReviewStart({ kind: 'finite', limit: 1 }))).session;
  await page.goto(`/review?sessionId=${session.id}`);
  const rate = (label: string) => page.getByRole('button', { name: new RegExp(`^(All )?${label}$`) }).click();
  const undo = page.getByRole('button', { name: 'Undo', exact: true });
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await rate('Easy');
  await expect.poll(async () => (await client.reviewSession(session.id)).state).toBe('complete');
  // Nobody who opens the session anew has seen this answer given.
  await nativeCore.crashRestart();
  await page.reload();
  await undo.click();
  await expect(page.getByRole('button', { name: 'Keep Easy', exact: true })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Keep Easy', exact: true })).toBeVisible();
  await rate('Struggled');
  await undo.click();
  await expect(page.getByRole('button', { name: 'Keep Struggled', exact: true })).toBeVisible();
});
