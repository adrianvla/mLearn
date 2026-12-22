import { randomUUID } from 'node:crypto';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect } from './fixture';
import { startInstitution } from '../../../tools/institution.mjs';

const allowed = new Set(['assignment', 'completed', 'performance', 'commandId']);

// PLAN M20 Review: connect a managed account, receive and complete an assignment, confirm the
// institution received only scoped evidence, attempt it offline and deliver later, then disconnect
// with personal content untouched.
test('M20 managed assignment, scoped evidence, offline queue and disconnect @m20 @settings @material @review', async ({ page, nativeCore }, info) => {
  test.setTimeout(300_000);
  page.setDefaultTimeout(20_000);
  const institution = await startInstitution();
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  try {
    // Wrong credentials are denied in place and change nothing.
    await page.goto('/settings?section=managed');
    await page.getByRole('textbox', { name: 'Institution address' }).fill(institution.issuer);
    await page.getByRole('textbox', { name: 'Access token' }).fill('not-the-token');
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('alert')).toHaveText(/^Access denied/);
    expect(await client.managed()).toEqual([]);

    // Connecting installs the mandated package through the trusted catalog and fetches the policy.
    await page.getByRole('textbox', { name: 'Access token' }).fill(institution.token);
    await page.getByRole('button', { name: 'Connect', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'North College' })).toBeVisible({ timeout: 120_000 });
    await expect(page.getByText('0 of 1 complete')).toBeVisible();
    await expect(page.getByText('Completion · Summary results')).toBeVisible();
    await page.screenshot({ path: info.outputPath('m20-settings-connected.png') });
    const desktop = page.viewportSize();
    await page.setViewportSize({ width: 390, height: 900 });
    await expect(page.getByRole('button', { name: 'Disconnect', exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('m20-settings-narrow.png'), fullPage: true });
    if (desktop) await page.setViewportSize(desktop);

    const personal = await client.createMaterial({
      commandId: randomUUID(), distinct: true, mediaImports: [],
      content: { packageId: 'org.mlearn.english', targetId: null, packageRevision: null, sense: null,
        phrase: 'my private note', reading: '', meaning: 'personal', context: '', notes: '', examples: [],
        source: null, attachments: [] },
    });
    if (personal.status !== 'saved') throw new Error('Personal Material was not saved');

    // The assignment is a filtered view of the one Material collection, badged by its institution.
    const practise = async () => {
      await page.goto('/materials');
      await page.getByRole('button', { name: 'Assignments', exact: true }).click();
      const card = page.getByTestId(/^material-card-/);
      await expect(card).toHaveCount(1);
      await expect(card.getByText('Managed by North College')).toBeVisible();
      await expect(page.getByText('my private note')).toHaveCount(0);
      await page.screenshot({ path: info.outputPath('m20-material-assignments.png') });
      await card.getByRole('button', { name: 'Practice assignment', exact: true }).click();
      await expect(page.getByTestId('review-cue')).toBeVisible();
      const sessionId = new URL(page.url()).searchParams.get('sessionId') ?? '';
      const { total } = await client.reviewSession(sessionId);
      if (!total) throw new Error('An assignment practice is finite');
      for (let item = 0; item < total; item++) {
        await expect(page.getByTestId('review-cue')).toBeVisible();
        await page.getByRole('button', { name: 'Reveal', exact: true }).click();
        await page.getByRole('button', { name: /^(All )?Fluent$/ }).click();
        await expect(page.getByText(`${item + 1} / ${total}`)).toBeVisible();
      }
      expect((await client.reviewSession(sessionId)).state).toBe('complete');
    };
    await practise();
    await expect.poll(() => [...institution.evidence.values()].some(event => event.completed === true), { timeout: 30_000 }).toBe(true);
    const delivered = [...institution.evidence.values()];
    for (const event of delivered) {
      expect(Object.keys(event).every(key => allowed.has(key))).toBe(true);
      expect(event.assignment).toBe('animals');
      if (event.performance) expect(event.performance.key.targetId).toBe('wn30:n:02121620:cat');
    }
    expect(JSON.stringify(delivered)).not.toContain('my private note');

    // Offline: the last policy stays active and the attempt queues durably until delivery.
    institution.setOffline(true);
    await practise();
    expect(institution.evidence.size).toBe(delivered.length);
    await page.goto('/settings?section=managed');
    await expect(page.getByRole('heading', { name: 'North College' })).toBeVisible();
    const [queued] = await client.managed();
    expect(queued?.pending).toBeGreaterThan(0);
    await nativeCore.crashRestart();
    expect((await client.managed())[0]?.pending).toBe(queued?.pending);
    institution.setOffline(false);
    await page.reload();
    await page.getByRole('button', { name: 'Sync now', exact: true }).click();
    await expect(page.getByTestId('managed-pending-North College')).toHaveText('0');
    expect((await client.managed())[0]?.pending).toBe(0);
    expect(institution.evidence.size).toBe(delivered.length + (queued?.pending ?? 0));
    await page.screenshot({ path: info.outputPath('m20-settings-synced.png') });

    // Disconnect removes the overlay only; personal content is untouched.
    await page.getByRole('button', { name: 'Disconnect', exact: true }).click();
    // One click only asks; the account stays until the learner confirms.
    const confirm = page.getByRole('dialog', { name: 'Disconnect North College?' });
    await expect(confirm).toBeVisible();
    expect(await client.managed()).toHaveLength(1);
    await confirm.getByRole('button', { name: 'Disconnect', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'North College' })).toHaveCount(0);
    const materials = await client.materials({ query: '', after: null, sourceId: null, includeExcluded: true });
    expect(materials.items.some(item => item.id === personal.material.id && item.content.phrase === 'my private note')).toBe(true);
  } finally {
    await institution.close();
  }
});
