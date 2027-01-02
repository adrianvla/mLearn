import path from 'node:path';
import { createRuntimeBrowserClient } from '../../../tools/runtime-browser-client';
import { test, expect, installPackage } from './fixture';
import { openKnowledge } from '../inspector-knowledge';
import { colouringAbility, named, testedLink } from '../words';

// PLAN M11 Review: open a source-filtered practice, suspend it, sync a different scope, resume
// the first task, exercise valid and unsupported grammar tasks, and inspect the difference between
// self-report and validated evidence.
test('M11 source practice, Word Sync on another scope, resume, grammar tasks and evidence kinds @reader @practice @review @knowledge @inspector @home', async ({ page, nativeCore }, info) => {
  test.setTimeout(420_000);
  page.setDefaultTimeout(20_000);
  const client = createRuntimeBrowserClient(nativeCore);
  const packageId = 'org.mlearn.english';
  await installPackage(page);

  // Source-filtered practice from the book's vocabulary, then suspend it.
  const book = await client.openDocument(path.resolve('tests/fixtures/reader/continuity.txt'), packageId);
  await page.goto(`/reader?id=${book.source.id}`);
  await expect(page.getByTestId('reader-document-ready').getByRole('button', { name: /^Children: / })).toBeVisible();
  await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
  await page.getByTestId('reader-side-panel').getByRole('button', { name: /^Practi[cs]e/ }).first().click();
  // The package starts here and answers for the page first; on a slow machine that alone takes longer than an expectation waits.
  await expect(page.getByRole('heading', { name: 'Word Practice', exact: true })).toBeVisible({ timeout: 30_000 });
  await expect(page.getByTestId('review-cue')).toBeVisible();
  const [practice] = await client.reviewSessions();
  if (!practice?.encounter) throw new Error('Source practice has no encounter');
  const cue = practice.encounter;
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await expect(page.getByText(/paused/i).first()).toBeVisible();

  // Sync a different scope while the first task stays suspended.
  await page.goto(`/review?activity=word_sync&packageId=${packageId}`);
  await page.getByRole('button', { name: 'Which words', exact: true }).click();
  await page.getByRole('textbox', { name: 'Search', exact: true }).fill('The small bridge is quiet.');
  await page.getByRole('button', { name: 'Start Word Sync', exact: true }).click();
  // Fresh words are not prepared yet: Word Sync says so in place and leads to preparation.
  await expect(page.getByTestId('word-sync-unprepared')).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await page.screenshot({ path: info.outputPath('m11-unprepared.png') });
  await page.getByRole('button', { name: 'Prepare words', exact: true }).click();
  const prepare = page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true });
  await prepare.click();
  // Prepare is hidden while preparing, so completion is the end of the progress line.
  await expect(page.getByText(/^Preparing words · /)).toHaveCount(0, { timeout: 300_000 });
  await expect(prepare).toHaveCount(0);
  await page.goto(`/review?activity=word_sync&packageId=${packageId}`);
  await page.getByRole('button', { name: 'Which words', exact: true }).click();
  await page.getByRole('textbox', { name: 'Search', exact: true }).fill('bridge');
  await page.getByRole('button', { name: 'Start Word Sync', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Word Sync', exact: true })).toBeVisible();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  const sessions = await client.reviewSessions();
  const wordSync = sessions.find(session => session.id !== practice.id);
  if (!wordSync?.encounter) throw new Error('Word Sync did not admit its own scope');
  expect(wordSync.encounter.parts.map(target => target.link)).not.toContain(testedLink(cue).link);
  await page.screenshot({ path: info.outputPath('m11-word-sync.png') });
  await page.getByRole('button', { name: 'Pause', exact: true }).click();

  // Resume the first task exactly where it was suspended.
  await page.getByRole('button', { name: 'Sessions', exact: true }).click();
  // The later Word Sync is the continuation; the suspended practice is reopened by its purpose.
  await page.getByRole('button', { name: /^Open session: Word Practice · / }).click();
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  expect((await client.reviewSession(practice.id)).encounter).toEqual(cue);

  // A valid typed grammar task runs the package validator; an undeclared one is refused.
  const grammar = await client.lookUp(named(packageId, 'org.mlearn.english:grammar/past-simple-negative'));
  const typed = (await client.review(client.prepareReviewStart({
    kind: 'item_practice', items: [{
      packageId, itemId: grammar.item.item, packageRevision: grammar.packageRevision,
      abilities: Object.keys(grammar.item.main), source: null,
    }],
  }))).session;
  await page.goto(`/review?sessionId=${typed.id}`);
  await page.getByRole('textbox', { name: 'Your response', exact: true }).fill('did not folded');
  await page.getByRole('button', { name: 'Check response', exact: true }).click();
  await page.getByRole('button', { name: 'Reveal', exact: true }).click();
  await expect(page.getByTestId('review-answer')).toBeVisible();
  const validated = await client.reviewSession(typed.id);
  expect(validated.encounter?.capture?.feedback?.parts.length).toBeGreaterThan(0);
  await expect(page.getByText('Feedback', { exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Next question', exact: true }).click();
  await expect.poll(async () => (await client.reviewSession(typed.id)).completed).toBe(1);
  await expect(client.review(client.prepareReviewStart({
    kind: 'item_practice', items: [{
      packageId, itemId: 'org.mlearn.english:grammar/undeclared-construction', packageRevision: grammar.packageRevision,
      abilities: Object.keys(grammar.item.main), source: null,
    }],
  }))).rejects.toThrow();

  // Evidence keeps a validated attempt distinct from a self-reported claim.
  await page.goto(`/reader?id=${book.source.id}`);
  await page.getByTestId('reader-document-ready').getByRole('button', { name: /^Children: / }).click();
  const inspector = page.getByTestId('inspector-panel');
  const ability = await colouringAbility(client, packageId);
  await openKnowledge(inspector);
  await inspector.getByRole('button', { name: ability.label, exact: true }).click();
  await inspector.getByRole('button', { name: `Mark ${ability.label} as known`, exact: true }).click();
  await inspector.getByRole('button', { name: 'Show history', exact: true }).first().click();
  const listed = inspector.getByTestId('knowledge-evidence').getByTestId(/^evidence-/);
  await expect(listed).toHaveCount(1);
  await expect(listed).toContainText('You said Known');
  await expect(listed).toContainText('The state comes from this');
  const checked = await client.evidence({ link: testedLink(validated.encounter).link, after: null });
  expect(checked.state).toBe('inferred_unknown');
  expect(checked.items).toMatchObject([{ now: true, what: { kind: 'answered', got: 'wrong', judge: 'check', response: 'did not folded' } }]);
  await page.screenshot({ path: info.outputPath('m11-evidence.png') });
});
