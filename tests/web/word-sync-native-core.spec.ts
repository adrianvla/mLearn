/// <reference types="node" />
import { test, expect } from '@playwright/test';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { mainLink, named, stateOf } from './words';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { builtInThemes } from '../../packages/theme/src/theme';
import { englishCatalog } from './native-profiles';
import { fromList } from './inspector-knowledge';

test('Word Sync preserves actual responses through restart and Undo @knowledge @practice @review @settings', async ({ page }, info) => {
  test.setTimeout(300_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('word-sync-profile'), template: englishCatalog() });
  const client = createRuntimeBrowserClient(backend);
  const packageId = 'org.mlearn.english';
  const itemId = `${packageId}:grammar/past-simple-negative`;
  const ability = `${packageId}:grammar-form`;
  const query = {
    packageId, ability,
    filter: { kind: 'text' as const, text: 'Past simple negative' },
    limit: 4,
  };
  try {
    // Given a real package catalog and a word without a state.
    await client.availablePackages();
    await client.installPackage(client.prepareInstall(packageId));
    expect((await client.prepareItemList(client.prepareCollection(packageId))).phase).toBe('succeeded');
    const word = named(packageId, itemId);
    const link = mainLink(await client.lookUp(word), ability);
    const items = await client.wordSyncCandidates(query);
    expect(items.map(item => item.itemId)).toEqual([itemId]);
    expect(items[0]?.abilities).toEqual([ability]);
    expect(items[0]?.source).toBeNull();
    const started = (await client.review(client.prepareReviewStart({
      kind: 'word_sync', query, items,
    }))).session;
    expect(started.encounter?.task?.responseSpec.kind).toBe('typed_text');
    expect(started.encounter?.conditions.scaffolds).toEqual([]);
    // What the learner says about it is a state, so no other Word Sync offers it. The one that runs goes on.
    expect(stateOf(await client.tap(client.prepareTap(word, link, 'known', fromList)), link)).toBe('known');
    expect(await client.wordSyncCandidates(query)).toEqual([]);
    expect((await client.materials({ query: '', after: null, sourceId: null, includeExcluded: true })).items).toEqual([]);
    await attachRuntimeBrowserQa(page, backend.url);
    for (const theme of builtInThemes) {
      await client.saveTheme(theme, (await client.snapshot()).revision);
      await page.goto(`/review?sessionId=${started.id}`);
      await expect(page.getByTestId('review-cue')).toBeVisible();
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await page.screenshot({ path: info.outputPath(`word-sync-question-${theme.id}-${width}.png`) });
      }
      await expect(page.getByRole('heading', { name: 'Word Sync', exact: true })).toBeVisible();
      await page.getByRole('button', { name: 'Sessions', exact: true }).click();
      // The only session is the continuation row, named by its purpose rather than an identifier.
      const reopen = page.getByRole('button', { name: /^Continue Word Sync: / });
      await expect(reopen).toHaveCount(1);
      await expect(reopen).toBeVisible();
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await page.screenshot({ path: info.outputPath(`word-sync-sessions-${theme.id}-${width}.png`) });
      }
      await reopen.click();
      await expect(page.getByTestId('review-cue')).toBeVisible();
    }

    // When an actual response is captured, then the native owner restarts before reveal.
    const input = page.getByRole('textbox', { name: 'Your response', exact: true });
    await input.fill(' DID NOT FOLD ');
    const captureCommitted = page.waitForResponse(response => response.url() === `${backend.url}/invoke`
      && response.request().method() === 'POST'
      && response.request().postDataJSON().command === 'execute_review_validation');
    await page.getByRole('button', { name: 'Check response', exact: true }).click();
    await captureCommitted;
    await expect(page.getByRole('button', { name: 'Check response', exact: true })).toHaveCount(0);
    await expect(input).not.toBeEditable();
    const captured = await client.reviewSession(started.id);
    expect(captured.encounter?.capture?.response).toEqual({ kind: 'typed_text', text: ' DID NOT FOLD ' });
    expect(captured.encounter?.capture?.feedback).toBeNull();
    await backend.crashRestart();
    await page.reload();
    await expect(input).toHaveValue(' DID NOT FOLD ');
    await expect(input).not.toBeEditable();
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    const revealed = await client.reviewSession(started.id);
    expect(revealed.encounter?.capture?.feedback?.parts.map(part => part.got)).toEqual(['right']);
    expect(revealed.encounter?.capture?.id).toBe(captured.encounter?.capture?.id);
    await page.getByRole('button', { name: 'Next question', exact: true }).click();
    await expect(page.getByTestId('review-cue')).toHaveCount(0);

    // Then state, evidence and Undo come from the same native history.
    expect((await client.reviewSession(started.id)).state).toBe('complete');
    const evidence = await client.evidence({ link, after: null });
    expect(evidence.state).toBe('inferred_known');
    const [answer, said] = evidence.items;
    if (!answer || !said) throw new Error('The tap and the answer must both be listed');
    expect(evidence.items).toHaveLength(2);
    expect(answer).toMatchObject({ undone: false, now: true,
      what: { kind: 'answered', got: 'right', judge: 'check', helped: false, response: ' DID NOT FOLD ' } });
    expect(said).toMatchObject({ undone: false, now: false, what: { kind: 'said', said: 'known' } });
    const after = async () => {
      const page = await client.evidence({ link, after: null });
      // An undo or a correction changes the answer that is listed and never adds or hides one.
      expect(page.items.map(item => item.id).sort()).toEqual([answer.id, said.id].sort());
      const find = (id: string) => page.items.find(item => item.id === id);
      return { state: page.state, answer: find(answer.id), said: find(said.id) };
    };
    expect(await client.wordSyncCandidates(query)).toEqual([]);
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    await expect(page.getByRole('button', { name: /^Keep / })).toBeVisible();
    expect(await client.reviewSession(started.id)).toMatchObject({ completed: 1, encounter: { correction: true } });
    // Going back shows the answer again and changes nothing about it.
    expect(await client.wordSyncCandidates(query)).toEqual([]);
    expect(await after()).toEqual({ state: 'inferred_known', answer, said });
    const correctionCommitted = () => page.waitForResponse(response => response.url() === `${backend.url}/invoke`
      && response.request().method() === 'POST'
      && response.request().postDataJSON().command === 'runtime_execute'
      && JSON.parse(response.request().postDataJSON().args.request).command?.kind === 'correct');
    const firstCorrection = correctionCommitted();
    await page.getByRole('button', { name: /^(All )?Missed$/ }).click();
    await firstCorrection;
    await expect(page.getByTestId('review-answer')).toHaveCount(0);
    const corrected = await after();
    // Correcting it is the learner's own word, and beats what the package said about it.
    expect(corrected.state).toBe('unknown');
    expect(corrected.answer).toMatchObject({ undone: false, corrected: true, now: true,
      what: { kind: 'answered', got: 'wrong', judge: 'self', worked: false } });
    expect(await client.wordSyncCandidates(query)).toEqual([]);
    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    await page.getByRole('button', { name: 'I worked it out', exact: true }).click();
    const workedOutCorrection = correctionCommitted();
    await page.getByRole('button', { name: /^(All )?Fluent$/ }).click();
    await workedOutCorrection;
    await expect(page.getByTestId('review-answer')).toHaveCount(0);
    // A right answer that was worked out is no clear evidence, so the state rests on the learner's word again.
    const workedOut = await after();
    expect(workedOut.state).toBe('known');
    expect(workedOut.answer).toMatchObject({ undone: false, corrected: true, now: false,
      what: { got: 'right', judge: 'self', worked: true } });
    expect(workedOut.said?.now).toBe(true);
    // It was still answered without help, so Word Sync has measured the word and does not offer it again.
    expect(await client.wordSyncCandidates(query)).toEqual([]);
    expect(backend.metadata().providerRequests).toBe(0);
  } finally {
    await backend.close();
  }
});
