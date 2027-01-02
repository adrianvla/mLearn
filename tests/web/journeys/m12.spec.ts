import { randomUUID } from 'node:crypto';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { test, expect, installPackage } from './fixture';
import { named, testedLink } from '../words';

// PLAN M12 Review: choose a scope with overlap and an unavailable subgroup, inspect coverage,
// complete a supported assessment, open the relevant practice and return, and see explicitly what
// the available scoring and evidence cannot conclude.
test('M12 Plan scope with overlap and an unavailable group, timed assessment, practice and return @m12 @plan @review @practice @knowledge @home', async ({ page, nativeCore }, info) => {
  test.setTimeout(1_800_000);
  page.setDefaultTimeout(20_000);
  const client = createRuntimeClient({ commandId: randomUUID, execute: request => nativeCore.invoke('runtime_execute', { request }) });
  const packageId = 'org.mlearn.japanese';
  await installPackage(page, /Japanese/);

  // The package's outcome is offered from Home's Plan destination; coverage first needs its words.
  await page.goto('/');
  await page.getByRole('button', { name: 'Plan', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Plan', exact: true })).toBeVisible();
  await expect(page.getByText('JLPT vocabulary (reference list)')).toBeVisible();
  await expect(page.getByText(/not an official syllabus/).first()).toBeVisible();
  await page.getByRole('button', { name: 'Prepare words', exact: true }).click();
  await page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true }).click();
  await expect(page.getByText(/^Preparing words · /)).toHaveCount(0, { timeout: 1_500_000 });
  await expect(page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true })).toHaveCount(0);

  // Return to the still-mounted Plan in place: it must see the words prepared in Knowledge.
  await page.getByRole('button', { name: 'Plan', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Plan', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Prepare words', exact: true })).toHaveCount(0);

  // Choose overlapping levels and a group this package cannot supply; save a deadline and daily time.
  for (const group of ['JLPT N5 vocabulary', 'JLPT N4 vocabulary', 'JLPT N3 vocabulary', 'Grammar'])
    await page.getByRole('button', { name: group, exact: true }).click();
  await page.getByRole('textbox', { name: 'Deadline (YYYY-MM-DD)', exact: true }).fill('2027-07-04');
  await page.getByRole('textbox', { name: 'Minutes per day', exact: true }).fill('20');
  await page.getByRole('button', { name: 'Save scope', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Save changes', exact: true })).toBeDisabled();
  const [saved] = await client.planGoals();
  expect(saved).toMatchObject({ packageId, deadline: '2027-07-04', dailyMinutes: 20, revision: 1 });

  // Coverage counts shared words once and keeps the unavailable group out of every count.
  const coverage = page.getByTestId('plan-coverage');
  await expect(coverage.getByText(/in more than one group, counted once$/)).toBeVisible();
  await expect(coverage.getByText('This language package has nothing for this part yet.')).toBeVisible();
  const inspected = await client.planCoverage(saved!);
  expect(inspected.overlappingItems).toBeGreaterThan(0);
  const memberships = inspected.groups.map(group => group.items);
  expect(inspected.distinctItems).toBeLessThan(memberships.reduce((sum, count) => sum + count, 0));
  expect(inspected.distinctItems).toBeGreaterThanOrEqual(Math.max(...memberships));
  expect(inspected.groups.find(group => group.label === 'Grammar')).toMatchObject({ items: 0,
    availability: { state: 'unavailable', reason: { kind: 'unsupplied' } } });
  const limits = page.getByTestId('plan-limits');
  await expect(limits.getByText('Grammar', { exact: true })).toBeVisible();
  await expect(limits.getByText('Not in this package, nothing concluded', { exact: true })).toBeVisible();
  await expect(limits.getByText('Community list, not an official syllabus or score', { exact: true })).toBeVisible();
  await expect(limits.getByText('No pass mark defined', { exact: true })).toBeVisible();
  await page.screenshot({ path: info.outputPath('m12-coverage.png'), fullPage: true });
  await limits.scrollIntoViewIfNeeded();
  await page.screenshot({ path: info.outputPath('m12-limits.png') });

  // A timed check runs closed-book under the shared learning session; a pause stops its clock.
  // The package also offers a checked form; this run keeps the self-graded one.
  await page.getByTestId(/assessment-row-.*timed-n5$/).getByRole('button', { name: 'Self-graded', exact: true }).click();
  await page.getByRole('button', { name: 'Start JLPT N5 timed vocabulary check', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Assessment', exact: true })).toBeVisible();
  await expect(page.getByTestId('assessment-clock')).toHaveText(/^Time left \d:\d\d$/);
  await expect(page.getByRole('button', { name: 'Undo', exact: true })).toHaveCount(0);
  await page.getByRole('button', { name: 'Pause', exact: true }).click();
  await page.getByRole('button', { name: 'Resume', exact: true }).click();
  for (let item = 0; item < 10; item++) {
    await expect(page.getByTestId('review-cue')).toBeVisible();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await page.getByRole('button', { name: item < 3 ? /^(All )?Missed$/ : /^(All )?Fluent$/ }).click();
    await expect(page.getByText(`${item + 1} / 10`)).toBeVisible();
  }
  await page.screenshot({ path: info.outputPath('m12-assessment-done.png') });
  await page.getByRole('button', { name: 'Show results', exact: true }).click();

  // Results link to the actual items, state what the scoring cannot conclude and open their practice.
  const result = page.getByTestId('assessment-result');
  await expect(result.getByText(/^7 of 10 correct$/)).toBeVisible();
  const resultLimits = page.getByTestId('assessment-limits');
  await expect(resultLimits.getByText('Self-graded after seeing the answer', { exact: true })).toBeVisible();
  await expect(resultLimits.getByText(/^10 of [\d,]+ asked, [\d,]+ untested$/)).toBeVisible();
  await expect(resultLimits.getByText(/They aren’t exam scores and don’t predict whether you pass/)).toBeVisible();
  await result.screenshot({ path: info.outputPath('m12-result.png') });
  await result.getByRole('button', { name: 'Practise 3 missed items', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Word Practice', exact: true })).toBeVisible();
  await expect(page.getByTestId('review-cue')).toBeVisible();
  const practice = (await client.reviewSessions()).find(session => session.mode.kind === 'item_practice');
  expect(practice?.mode.kind === 'item_practice' && practice.mode.items.length).toBe(3);
  await page.screenshot({ path: info.outputPath('m12-practice.png') });

  // Return lands on the same result, which still distinguishes what can and cannot be concluded.
  await page.getByRole('button', { name: 'Back to Plan', exact: true }).click();
  await expect(result.getByText(/^7 of 10 correct$/)).toBeVisible();
  await expect(resultLimits.getByText(/^10 of [\d,]+ asked, [\d,]+ untested$/)).toBeVisible();

  // The checked form: pick among written forms from the same list; Rust scores each pick.
  await result.getByRole('button', { name: 'Back to Plan', exact: true }).click();
  const checkedRow = page.getByTestId(/assessment-row-.*check-n5$/);
  await expect(checkedRow.getByRole('button', { name: 'Checked · 4 choices', exact: true })).toHaveAttribute('aria-pressed', 'true');
  // Native admission builds and validates the checked tasks before Review can render.
  const [admission] = await Promise.all([
    page.waitForResponse(response => {
      if (response.url() !== `${nativeCore.url}/invoke` || response.request().method() !== 'POST') return false;
      const invocation = response.request().postDataJSON();
      if (invocation.command !== 'runtime_execute') return false;
      const request = JSON.parse(invocation.args.request);
      const mode = request.command?.start?.mode;
      return request.type === 'review' && request.command.kind === 'start'
        && mode?.kind === 'assessment' && mode.query.checked === true;
    }),
    checkedRow.getByRole('button', { name: 'Start JLPT N5 vocabulary check', exact: true }).click(),
  ]);
  expect(admission.ok(), 'checked assessment admission succeeded').toBe(true);
  await expect(page.getByRole('heading', { name: 'Assessment', exact: true })).toBeVisible();
  for (const pick of ['wrong', 'right'] as const) {
    await expect(page.getByRole('button', { name: 'Check response', exact: true })).toBeVisible();
    const active = (await client.reviewSessions()).find(session => session.mode.kind === 'assessment' && session.state === 'active');
    const encounter = active?.encounter;
    const spec = encounter?.task?.responseSpec;
    const itemId = encounter && 'itemId' in encounter ? encounter.itemId : null;
    if (!encounter || spec?.kind !== 'choice_id' || !itemId) throw new Error('The checked form did not admit a choice task');
    const { item } = await client.lookUp(named(packageId, itemId));
    // The answer is the spelling the question is about, which can differ from the title of the entry.
    const [link, end] = testedLink(encounter).link.split('>');
    const answer = item.links.find(value => value.link === link)?.ends[end!]?.shown[0]?.v;
    if (!answer) throw new Error('The entry does not explain what is asked');
    const option = spec.options.find(value => (value.label === answer) === (pick === 'right'));
    if (!option) throw new Error('The choice lacks the answer or an alternative');
    await page.getByRole('button', { name: option.label, exact: true }).click();
    await page.getByRole('button', { name: 'Check response', exact: true }).click();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByText(pick === 'right' ? 'Correct' : 'Incorrect', { exact: true })).toBeVisible();
    if (pick === 'wrong') await page.screenshot({ path: info.outputPath('m12-checked-choice.png') });
    await page.getByRole('button', { name: 'Next question', exact: true }).click();
  }
  await page.getByRole('button', { name: 'End assessment', exact: true }).click();
  await page.getByRole('button', { name: 'Show results', exact: true }).click();
  await expect(result.getByTestId('assessment-grading')).toHaveText(/^Checked · Ended early · /);
  await expect(result.getByText(/^1 of 10 correct$/)).toBeVisible();
  await expect(resultLimits.getByText('Self-graded after seeing the answer', { exact: true })).toHaveCount(0);
  const checked = (await client.reviewSessions()).find(session => session.mode.kind === 'assessment'
    && session.mode.query.checked);
  if (!checked) throw new Error('The checked run was not recorded');
  const scored = await client.assessmentResult(checked.id);
  expect(scored.grading).toBe('validated');
  expect(scored.sections[0]?.items.slice(0, 3).map(item => item.outcome)).toEqual(['incorrect', 'correct', 'unanswered']);
  await result.screenshot({ path: info.outputPath('m12-checked-result.png') });
});
