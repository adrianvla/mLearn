/// <reference types="node" />
import { test, expect } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { resolve } from 'node:path';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import type { ReviewMode, ReviewSession } from '@mlearn/contracts';
import { builtInThemes } from '../../packages/theme/src/theme';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { openKnowledge, closeInspector } from './inspector-knowledge';
import { anHourLater } from './journeys/fixture';
import { testedLink } from './words';

test('active native Review survives management roundtrips without replacing its encounter @review @home @knowledge @material @reader @inspector', async ({ page }, info) => {
  test.setTimeout(180_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('review-management-profile') });
  const client = createRuntimeBrowserClient(backend);
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/');
    await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*English/ }).click();
    await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
    const document = await client.openDocument(resolve('tests/fixtures/reader/continuity.txt'), 'org.mlearn.english');
    await page.goto(`/reader?id=${document.source.id}`);
    await page.getByTestId('reader-document-ready').getByRole('button', { name: 'Children: untracked', exact: true }).click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Capture Children', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    await closeInspector(page);
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await expect(page.getByTestId('home-open-review')).toBeVisible();
    await anHourLater(backend);
    await page.goto('/');
    await page.getByTestId('home-open-review').click();
    await page.getByRole('button', { name: 'Session size', exact: true }).click();
    await page.getByRole('textbox', { name: 'Finite Review limit', exact: true }).fill('1');
    await page.getByRole('button', { name: 'Start finite Review', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Sessions', exact: true })).toBeVisible();
    const started = (await client.reviewSessions())[0];
    if (!started) throw new Error('Scheduled native Review did not retain its session');
    if (!started.encounter) await page.getByRole('button', { name: 'Next', exact: true }).click();
    await expect(page.getByTestId('review-cue')).toBeVisible();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    const revealed = await client.reviewSession(started.id);
    if (!revealed.encounter) throw new Error('Native Review did not retain the revealed encounter');

    for (const width of [1080, 390]) {
      await page.setViewportSize({ width, height: 900 });
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      const drafts = [
        { screen: 'Knowledge', label: 'Search Knowledge', value: `Knowledge draft ${width}` },
        { screen: 'Material', label: 'Search Material', value: `Material draft ${width}` },
      ];
      for (const draft of drafts) {
        await page.getByRole('button', { name: draft.screen, exact: true }).click();
        await page.getByRole('textbox', { name: draft.label, exact: true }).fill(draft.value);
        await page.getByRole('button', { name: 'Home', exact: true }).click();
      }
      await page.getByTestId('home-open-review').click();
      await expect(page.getByText('1-item Review', { exact: true })).toBeVisible();
      await expect(page.getByRole('button', { name: new RegExp(started.id) })).toHaveCount(0);
      await page.getByRole('button', { name: /^Continue Review: 1-item Review/ }).click();
      await expect(page.getByTestId('review-answer')).toBeVisible();
      expect((await client.reviewSession(started.id)).encounter).toEqual(revealed.encounter);
      expect(await client.reviewSessions()).toHaveLength(1);
      await page.screenshot({ path: info.outputPath(`review-management-restored-${width}.png`) });
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      for (const draft of drafts) {
        await page.getByRole('button', { name: draft.screen, exact: true }).click();
        await expect(page.getByRole('textbox', { name: draft.label, exact: true })).toHaveValue(draft.value);
        await page.getByRole('button', { name: 'Home', exact: true }).click();
      }
      await page.getByTestId('home-open-review').click();
      await page.getByRole('button', { name: /^Continue Review: 1-item Review/ }).click();
      await expect(page.getByTestId('review-answer')).toBeVisible();
    }
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await backend.crashRestart();
    await page.reload();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Resume', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Sessions', exact: true }).click();
    await page.getByRole('button', { name: /^Continue Review: 1-item Review/ }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    const resumed = await client.reviewSession(started.id);
    expect(resumed.state).toBe('active');
    expect(resumed.encounter).toEqual(revealed.encounter);
    expect(resumed.completed).toBe(0);
    expect(backend.metadata().providerRequests).toBe(0);
  } finally {
    await backend.close();
  }
});

test('Inspector evidence lists every answer and word of the learner through Undo, paging and restart @inspector @knowledge @reader @material @review', async ({ page }, info) => {
  test.setTimeout(180_000);
  const backend = await startRuntimeBrowserQa({
    profile: `${process.env.RUN_TMP ?? '.mlearn/m10'}/knowledge-evidence-${randomUUID()}`,
  });
  const client = createRuntimeBrowserClient(backend);
  try {
    // Given: a real source-selected canonical word captured through Inspector.
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/');
    await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*English/ }).click();
    await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
    const document = await client.openDocument(resolve('tests/fixtures/reader/continuity.txt'), 'org.mlearn.english');
    await page.goto(`/reader?id=${document.source.id}`);
    const word = page.getByTestId('reader-document-ready').getByRole('button', { name: 'Children: untracked', exact: true });
    await word.click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Capture Children', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    const materials = await client.materials({ after: null, query: '', sourceId: document.source.id, includeExcluded: true });
    expect(materials.items).toHaveLength(1);
    const material = materials.items[0];
    expect(material.content.source?.sourceId).toBe(document.source.id);
    await closeInspector(page);
    let tested: ReturnType<typeof testedLink> | null = null;
    let latest: ReviewSession | null = null;
    for (let index = 0; index < 17; index++) {
      let mode: ReviewMode = {
        kind: 'practice', items: [{ materialId: material.id, source: null }],
      };
      // Mix genuine canonical evidence with the existing authored attempts.
      if (index === 16) {
        const { packageId, packageRevision, targetId, source } = material.content;
        if (!tested || !packageRevision || !targetId || !source)
          throw new Error('The real captured word must retain its canonical source identity');
        mode = { kind: 'target_practice', items: [{
          packageId, packageRevision, targetId, capabilities: [tested.ability], source,
        }] };
      }
      let session: ReviewSession = (await client.review(client.prepareReviewStart(mode))).session;
      const encounter = session.encounter;
      if (!encounter) throw new Error('Actual package did not admit the captured Material');
      const asked = testedLink(encounter);
      tested ??= asked;
      expect(asked).toEqual(tested);
      session = (await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: encounter.id }))).session;
      latest = (await client.review(client.prepareReviewMutation(session, {
        kind: 'submit', response: { encounterId: encounter.id, grades: encounter.targets.map(target => ({
          targetId: target.id, quality: index === 16 ? 'missed' : 'fluent', method: 'remembered', easy: false,
        })) },
      }))).session;
      if (index < 16 && latest.state === 'active')
        await client.review(client.prepareReviewMutation(latest, { kind: 'pause' }));
    }
    if (!tested || !latest) throw new Error('Physical Review attempts were not recorded');
    const query = { link: tested.link, after: null };
    const initial = await client.evidence(query);
    expect(initial.items).toHaveLength(16);
    expect(initial.state).toBe('unknown');
    const slip = initial.items[0];
    expect(slip).toMatchObject({ what: { kind: 'answered', got: 'wrong', judge: 'self' }, undone: false, now: true });
    const back = (await client.review(client.prepareReviewMutation(latest, { kind: 'undo' }))).session;
    const correction = back.encounter;
    if (!correction) throw new Error('Undo did not restore the physical encounter');
    // Going back only shows the answer again.
    expect(await client.evidence(query)).toEqual(initial);
    // Submitting it without any rating takes it back.
    const takenBack = (await client.review(client.prepareReviewMutation(back, {
      kind: 'correct', response: { encounterId: correction.id, grades: correction.targets.map(target => ({
        targetId: target.id, quality: null, method: 'remembered', easy: false,
      })) },
    }))).session;
    // An answer taken back stays listed. The state rests on the first right one, because all the others came
    // moments after a solution was shown and count as helped.
    const withdrawn = await client.evidence(query);
    expect(withdrawn.state).toBe('known');
    expect(withdrawn.items[0]).toEqual({ ...slip, undone: true, now: false });
    expect(withdrawn.items[1]).toMatchObject({ what: { kind: 'answered', got: 'right', helped: true }, now: false });
    expect(withdrawn.items.some(item => item.now)).toBe(false);
    const earlier = await client.evidence({ ...query, after: withdrawn.next });
    expect(earlier.items.at(-1)).toMatchObject({ what: { kind: 'answered', got: 'right', helped: false }, now: true });
    const again = (await client.review(client.prepareReviewMutation(takenBack, { kind: 'undo' }))).session;
    expect(again.encounter?.id).toBe(correction.id);
    await client.review(client.prepareReviewMutation(again, {
      kind: 'correct', response: { encounterId: correction.id, grades: correction.targets.map(target => ({
        targetId: target.id, quality: 'struggled', method: 'worked_out', easy: false,
      })) },
    }));
    const corrected = await client.evidence(query);
    expect(corrected.state).toBe('known');
    expect(corrected.items[0]).toMatchObject({
      id: slip.id, t: slip.t, what: { kind: 'answered', got: 'shaky', worked: true }, corrected: true, undone: false, now: false,
    });
    const description = await client.describeLanguage(material.content.packageId);
    const capability = description.abilities.find(value => value.id === tested?.ability);
    if (!capability) throw new Error('Actual evidence capability has no package label');

    // When: the same Inspector opens the bounded native evidence, after the
    // learner says the opposite of what the answers gave.
    await word.click();
    await openKnowledge(inspector);
    await inspector.getByRole('button', { name: capability.label, exact: true }).click();
    await inspector.getByRole('button', { name: `Claim ${capability.label} unknown`, exact: true }).click();
    await expect(inspector.getByRole('button', { name: `Claim ${capability.label} unknown`, exact: true })).toHaveAttribute('aria-pressed', 'true');
    await inspector.getByRole('button', { name: 'Inspect evidence', exact: true }).click();
    const evidence = inspector.getByTestId('knowledge-evidence');
    const events = evidence.getByTestId(/^evidence-/);
    const entry = evidence.getByTestId(`evidence-${slip.id}`);
    await expect(evidence.getByTestId('knowledge-now')).toHaveText(/^Now\s*Unknown$/);
    await expect(events).toHaveCount(16);
    await expect(events.first()).toContainText('You said Unknown');
    await expect(evidence.getByText(/The state comes from this/)).toHaveCount(1);
    await expect(events.first()).toContainText('The state comes from this');
    await expect(entry).toContainText('Almost');
    await expect(entry).toContainText('Rated by you · Worked out · With help · Corrected');
    await entry.scrollIntoViewIfNeeded();
    await page.screenshot({ path: info.outputPath('evidence-corrected-desktop.png') });
    await evidence.getByRole('button', { name: 'Older evidence', exact: true }).click();
    await expect(events).toHaveCount(2);
    await expect(events.last()).toContainText('Correct');
    await expect(evidence.getByRole('button', { name: 'Older evidence', exact: true })).toHaveCount(0);
    await evidence.getByRole('button', { name: 'Refresh evidence', exact: true }).click();
    await expect(events).toHaveCount(16);
    await evidence.getByRole('button', { name: 'Back to entry', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Inspect evidence', exact: true })).toBeFocused();
    await openKnowledge(inspector);
    await closeInspector(page);

    // Then: restart and either theme retain the same events and state;
    // only the bounded Inspector body scrolls and its dismissal returns focus.
    const said = await client.evidence(query);
    expect(said.state).toBe('unknown');
    expect(said.items[0]).toMatchObject({ what: { kind: 'said', said: 'unknown' }, at: 'inspector', now: true });
    await backend.crashRestart();
    expect(await client.evidence(query)).toEqual(said);
    for (const theme of builtInThemes) {
      await client.saveTheme(theme, (await client.snapshot()).revision);
      await page.goto(`/reader?id=${document.source.id}`);
      const current = page.getByTestId('reader-document-ready').getByRole('button', { name: 'Children: unknown', exact: true });
      await current.click();
      await openKnowledge(inspector);
      await inspector.getByRole('button', { name: capability.label, exact: true }).click();
      await inspector.getByRole('button', { name: 'Inspect evidence', exact: true }).click();
      await expect(events).toHaveCount(16);
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await evidence.getByRole('button', { name: 'Back to entry', exact: true }).scrollIntoViewIfNeeded();
        await page.screenshot({ path: info.outputPath(`evidence-${theme.id}-${width}-top.png`) });
        await entry.scrollIntoViewIfNeeded();
        await expect(entry).toBeInViewport();
        await page.screenshot({ path: info.outputPath(`evidence-${theme.id}-${width}-corrected.png`) });
        const older = evidence.getByRole('button', { name: 'Older evidence', exact: true });
        await older.scrollIntoViewIfNeeded();
        await expect(older).toBeInViewport();
        const bounds = await inspector.boundingBox();
        if (!bounds) throw new Error('Inspector has no rendered bounds');
        expect(bounds.x).toBeGreaterThanOrEqual(0);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(width);
        await page.screenshot({ path: info.outputPath(`evidence-${theme.id}-${width}-end.png`) });
      }
      await page.keyboard.press('Escape');
      await expect(inspector).toHaveCount(0);
      await expect(current).toBeFocused();
    }
  } finally {
    await backend.close();
  }
});
