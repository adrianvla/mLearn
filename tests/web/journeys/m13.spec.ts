import { resolve } from 'node:path';
import type { AttemptQuality, MaterialId, ReviewSession } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { closeInspector } from '../inspector-knowledge';
import { expect, installPackage, test } from './fixture';
import { testedLink } from '../words';

const packageId = 'org.mlearn.english';
const practice = (client: RuntimeClient, materialId: MaterialId) =>
  client.review(client.prepareReviewStart({ kind: 'practice', items: [{ materialId, source: null }] }));

/** Answers the card in every direction it is asked. */
async function record(client: RuntimeClient, initial: ReviewSession, quality: AttemptQuality) {
  let session = initial;
  while (session.state !== 'complete') {
    if (!session.encounter) session = (await client.review(client.prepareReviewMutation(session, { kind: 'next' }))).session;
    const encounter = session.encounter;
    if (!encounter) throw new Error('The package did not admit the captured exercise');
    const revealed = await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }));
    session = (await client.review(client.prepareReviewMutation(revealed.session, {
      kind: 'submit', response: {
        encounterId: encounter.id,
        grades: encounter.targets.map(target => ({ targetId: target.id, quality, method: 'remembered', easy: false })),
      },
    }))).session;
  }
}

test('M13 Plan compares a gap, continued reading and deferral without changing admitted work @m13 @plan @reader @review @inspector', async ({ page, nativeCore }, info) => {
  test.setTimeout(240_000);
  page.setDefaultTimeout(20_000);
  const client = createRuntimeBrowserClient(nativeCore);
  await installPackage(page);
  const panel = page.getByTestId('learning-next-action');
  const inspector = page.getByRole('dialog', { name: 'Runtime Inspector' });
  const inspect = () => panel.getByRole('button', { name: 'Why this action?' }).click();

  // No observed opportunity. Deferring must not invent a task or start an empty Review.
  await page.goto(`/plan?packageId=${packageId}`);
  await expect(panel.getByText('Nothing to do right now', { exact: true })).toBeVisible();
  await expect(panel.getByRole('button', { name: 'Open activity' })).toHaveCount(0);
  expect(await client.reviewSessions()).toHaveLength(0);

  const book = await client.openDocument(resolve('tests/fixtures/reader/continuity.txt'), packageId);
  await page.goto(`/reader?id=${book.source.id}`);
  await page.getByRole('button', { name: /^Children: / }).first().click();
  const word = page.getByTestId('inspector-panel');
  await word.getByRole('button', { name: 'Capture Children', exact: true }).click();
  await expect(word.getByRole('button', { name: 'Open saved Children: revision 1', exact: true })).toBeVisible();
  await closeInspector(page);
  const { items: [card] } = await client.materials({ after: null, query: '', sourceId: book.source.id, includeExcluded: false });
  if (!card) throw new Error('No Material was captured from the open book');

  // Identical source and target, contrasting fixed response sequences through real admission.
  for (const grade of ['missed', 'missed', 'missed'] as const)
    await record(client, (await practice(client, card.id)).session, grade);
  await page.goto(`/plan?packageId=${packageId}`);
  await expect(panel.getByText('Practise a gap', { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('m13-recommendation.png') });
  await inspect();
  await expect(inspector.getByText(/^Continue reading · /)).toBeVisible();
  await expect(inspector.getByText('Nothing to do right now', { exact: true })).toBeVisible();
  await expect(inspector.getByText(/3 independent responses/)).toBeVisible();
  const weak = await inspector.getByTestId('decision-estimate').innerText();
  await expect(inspector.getByTestId('decision-estimate')).toContainText(/plausible range \d+%–\d+%/);
  await page.screenshot({ path: info.outputPath('m13-gap-inspection.png') });
  await page.keyboard.press('Escape');
  await panel.getByRole('button', { name: 'Open activity' }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  const admitted = (await client.reviewSessions()).find(session => session.state === 'active');
  if (!admitted?.encounter) throw new Error('The recommendation did not admit its actual exercise');
  const { link } = testedLink(admitted.encounter);
  const before = await client.evidence({ link, after: null });
  expect(before.state).toBe('unknown');
  expect(before.items).toHaveLength(3);
  expect(before.items.map(item => item.now)).toEqual([true, false, false]);

  await page.getByRole('button', { name: 'Back to Plan', exact: true }).click();
  await expect(panel.getByText('Resume learning session', { exact: true })).toBeVisible();
  expect(await client.reviewSession(admitted.id)).toEqual(admitted);
  expect(await client.evidence({ link, after: null })).toEqual(before);
  // The learner finishes the admitted exercise; it ends like any single-item Practice.
  await record(client, admitted, 'fluent');
  for (const grade of ['fluent', 'fluent', 'fluent', 'fluent', 'fluent', 'fluent'] as const)
    await record(client, (await practice(client, card.id)).session, grade);
  await nativeCore.crashRestart();
  await page.reload();
  await expect(panel.getByText('Continue reading', { exact: true })).toBeVisible();
  await inspect();
  await expect(inspector.getByText(/^Practise for retention · /)).toBeVisible();
  await expect(inspector.getByText(/10 independent responses/)).toBeVisible();
  await expect(inspector.getByTestId('decision-estimate')).not.toHaveText(weak);
  await page.setViewportSize({ width: 420, height: 860 });
  await expect(inspector.getByRole('heading', { name: 'Alternatives' })).toBeVisible();
  await page.screenshot({ path: info.outputPath('m13-continue-narrow.png') });
  await page.keyboard.press('Escape');
  await panel.getByRole('button', { name: 'Open activity' }).click();
  await expect(page).toHaveURL(new RegExp(`/reader\\?.*${book.source.id}`));
  await expect(page.getByRole('button', { name: /^Children: / }).first()).toBeVisible();
});
