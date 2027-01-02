import { builtInThemes } from '@mlearn/theme';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { expect, installPackage, test } from './journeys/fixture';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { englishCatalog } from './native-profiles';
import type { ReviewSession } from '@mlearn/contracts';
import { named } from './words';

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

test('the Progress bar divides every answer its percentage counts, whichever page is open @knowledge', async ({ page, nativeCore }) => {
  const client = createRuntimeBrowserClient(nativeCore);
  await nativeCore.invoke('seed_review_history', {});
  await installPackage(page);
  for (const phrase of ['harbour', 'lantern', 'anchor']) {
    const written = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial('org.mlearn.english'), phrase, meaning: 'invented' }));
    if (written.status !== 'saved') throw new Error('Material was not saved');
  }
  // Due cards are answered without help, so these count; one in three is almost right.
  let session = (await client.review(client.prepareReviewStart({ kind: 'finite', limit: 3 }))).session;
  for (const quality of ['struggled', 'fluent', 'missed'] as const) {
    if (!session.encounter) session = (await client.review(client.prepareReviewMutation(session, { kind: 'next' }))).session;
    const encounter = session.encounter;
    if (!encounter) throw new Error('Nothing is due');
    session = (await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }))).session;
    session = (await client.review(client.prepareReviewMutation(session, { kind: 'submit', response: { encounterId: encounter.id,
      grades: encounter.parts.map(target => ({ partId: target.id, quality, way: 'remembered', easy: false })) } }))).session;
  }
  await page.goto('/knowledge?view=progress');
  await page.getByRole('combobox', { name: /^Knowledge language: / }).click();
  await page.getByRole('option', { name: 'All languages', exact: true }).click();
  const totals = page.getByTestId('progress-totals');
  await expect(totals.getByLabel('27 answers', { exact: true })).toBeVisible();
  const results = page.getByTestId('progress-results');
  await expect(results).toHaveText(/^Correct \d+Almost \d+Incorrect \d+$/);
  const shown = await results.innerText();
  const [correct, almost, incorrect] = (shown.match(/\d+/g) ?? []).map(Number);
  const checks = correct + almost + incorrect;
  await expect(totals.getByLabel(`${checks} parts checked`, { exact: true })).toBeVisible();
  await expect(totals.getByLabel(`${Math.round(correct / checks * 100)}% correct`, { exact: true })).toBeVisible();
  expect((await results.getByTestId('proportion').nth(1).boundingBox())?.width).toBeGreaterThanOrEqual(10);
  // One shape: the parts touch with straight edges, and only the whole bar has round ends.
  const parts = await results.getByTestId('proportion').evaluateAll(shown => shown.map(part => {
    const { left, right } = part.getBoundingClientRect();
    return { left, right, radius: getComputedStyle(part).borderRadius, bar: getComputedStyle(part.parentElement!).borderRadius };
  }));
  expect(parts.slice(1).map((part, at) => Math.round((part.left - parts[at]!.right) * 10) / 10)).toEqual(parts.slice(1).map(() => 0));
  expect(new Set(parts.map(part => part.radius))).toEqual(new Set(['0px']));
  expect(parseFloat(parts[0]!.bar)).toBeGreaterThan(5);
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(page.getByTestId('progress-entry')).toHaveCount(11);
  expect(await results.innerText()).toBe(shown);
});

for (const width of [390, 1280])
  test(`each row of Progress names its word, and a press opens it, at ${width}px @knowledge @inspector`, async ({ page, nativeCore }) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height: 844 });
    const client = createRuntimeBrowserClient(nativeCore);
    await nativeCore.offerTide();
    await installPackage(page, 'Tide');
    await installPackage(page, 'English');
    await page.goto('/knowledge?packageId=example.tide');
    await page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true }).click();
    await expect(page.getByTestId(/^knowledge-item-/).first()).toBeVisible({ timeout: 30_000 });
    const miss = async ({ id }: ReviewSession) => {
      const session = await client.reviewSession(id), encounter = session.encounter;
      if (!encounter) throw new Error('Nothing is asked');
      const { session: shown } = await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }));
      await client.review(client.prepareReviewMutation(shown, { kind: 'submit', response: { encounterId: encounter.id,
        grades: encounter.parts.map(part => ({ partId: part.id, quality: 'missed' as const, way: 'remembered' as const, easy: false })) } }));
    };
    // One word stands in the list of its language, the other only in what the learner saved.
    const boat = await client.lookUp(named('example.tide', 'tide:sign/boat'));
    await miss((await client.review(client.prepareReviewStart({ kind: 'item_practice', items: [{ packageId: 'example.tide', itemId: boat.item.item,
      packageRevision: boat.packageRevision, abilities: ['example.tide:understand'], source: null }] }))).session);
    const written = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial('org.mlearn.english'), phrase: 'invented harbour', meaning: 'invented' }));
    if (written.status !== 'saved') throw new Error('Material was not saved');
    await miss((await client.review(client.prepareReviewStart({ kind: 'finite', limit: 1 }))).session);
    const { items } = await client.progress({ scope: null, ability: null, after: null });
    // Two Reviews within one second have no order; answers of one Review do.
    expect(items.map(({ word }) => word?.kind).sort()).toEqual(['listed', 'saved']);
    await page.goto('/knowledge?view=progress');
    await page.getByRole('combobox', { name: /^Knowledge language: / }).click();
    await page.getByRole('option', { name: 'All languages', exact: true }).click();
    const rows = page.getByTestId('progress-entry');
    await expect(rows).toHaveCount(items.length);
    for (const [at, { word }] of items.entries()) {
      if (!word) throw new Error('An answer does not know its word');
      await expect(rows.nth(at)).toContainText(word.kind === 'listed' ? word.summary.title : word.phrase);
    }
    const at = items.findIndex(({ word }) => word?.kind === 'listed');
    const word = items[at]?.word;
    if (word?.kind !== 'listed') throw new Error('No answer is about a listed word');
    // The word stands where the rest of its row begins, and only the word can be pressed.
    const shown = rows.nth(at).getByRole('button', { name: word.summary.title, exact: true });
    const [name, place] = [await shown.boundingBox(), await rows.nth(at).getByText('Practice', { exact: true }).boundingBox()];
    if (!name || !place) throw new Error('The row is not drawn');
    expect(Math.abs(name.x - place.x)).toBeLessThanOrEqual(1);
    expect(name.width).toBeLessThan(120);
    await shown.click();
    await expect(page.getByTestId('inspector-panel')).toContainText(word.summary.title);
  });

for (const width of [390, 1280])
  test(`a result that is not in the totals says why in its row, at ${width}px @knowledge`, async ({ page, nativeCore }, info) => {
    test.setTimeout(120_000);
    await page.setViewportSize({ width, height: 844 });
    const client = createRuntimeBrowserClient(nativeCore);
    await nativeCore.offerTide();
    await installPackage(page, 'Tide');
    const boat = await client.lookUp(named('example.tide', 'tide:sign/boat'));
    // The second time, the solution of the first was shown a moment ago.
    for (let time = 0; time < 2; time += 1) {
      const { session } = await client.review(client.prepareReviewStart({ kind: 'item_practice', items: [{ packageId: 'example.tide', itemId: boat.item.item,
        packageRevision: boat.packageRevision, abilities: ['example.tide:understand'], source: null }] }));
      const encounter = session.encounter;
      if (!encounter) throw new Error('Nothing is asked');
      const { session: shown } = await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }));
      await client.review(client.prepareReviewMutation(shown, { kind: 'submit', response: { encounterId: encounter.id,
        grades: encounter.parts.map(part => ({ partId: part.id, quality: 'fluent' as const, way: 'remembered' as const, easy: false })) } }));
    }
    const { items } = await client.progress({ scope: null, ability: null, after: null });
    expect(items.map(({ observations }) => observations.some(({ helped }) => helped))).toContain(true);
    const rows = page.getByTestId('progress-entry');
    const open = async () => {
      await page.goto('/knowledge?view=progress');
      await page.getByRole('combobox', { name: /^Knowledge language: / }).click();
      await page.getByRole('option', { name: 'All languages', exact: true }).click();
      await expect(rows).toHaveCount(items.length);
    };
    await open();
    for (const [at, { observations }] of items.entries()) await expect(rows.nth(at).getByText('Doesn’t count: there was help, or the answer had just been shown.', { exact: true }))
      .toHaveCount(observations.some(({ helped }) => helped) ? 1 : 0);
    for (const [at, theme] of builtInThemes.slice(0, 2).entries()) {
      await client.saveTheme(theme, (await client.snapshot()).revision);
      await open();
      await page.screenshot({ path: info.outputPath(`not-counted-${width}-${at ? 'dark' : 'light'}.png`), animations: 'disabled' });
    }
  });

test('Progress without an answer leads to Review @knowledge @review', async ({ page, nativeCore }) => {
  void nativeCore;
  await page.goto('/knowledge');
  await page.getByRole('button', { name: 'Progress', exact: true }).click();
  await expect(page.getByText('No answers yet.', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Start Review', exact: true }).click();
  await expect(page).toHaveURL(/\/review/);
});

test('a Progress view narrowed to a skill without answers leads back to all answers @knowledge', async ({ page }, info) => {
  test.setTimeout(300_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('progress-skill-profile'), template: englishCatalog() });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/knowledge?packageId=org.mlearn.english&view=progress');
    await expect(page.getByText('No answers yet.', { exact: true })).toBeVisible();
    await page.getByRole('combobox', { name: /^What to show/ }).click();
    await page.getByRole('option').nth(1).click();
    await expect(page.getByText('No answers match this view.', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Show all answers', exact: true }).click();
    await expect(page.getByText('No answers yet.', { exact: true })).toBeVisible();
    await expect(page.getByRole('button', { name: 'Start Review', exact: true })).toBeVisible();
  } finally { await backend.close(); }
});

test('Storage lists budgeted categories and never offers to shorten the history @settings', async ({ page, nativeCore }) => {
  await nativeCore.invoke('seed_review_history', {});
  await page.goto('/settings?section=storage');
  // Answers are kept for good as part of Knowledge, which has no limit; what a Review showed has one.
  await expect(page.getByText('What you answered, met and know, and when to review it', { exact: true })).toBeVisible();
  await expect(page.getByText('Review sessions', { exact: true })).toBeVisible();
  await expect(page.getByText(/ of 128 MB$/)).toHaveCount(1);
  await expect(page.getByRole('button', { name: /compact/i })).toHaveCount(0);
});
