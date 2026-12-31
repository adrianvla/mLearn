/// <reference types="node" />
import { test, expect } from '@playwright/test';
import { resolve } from 'node:path';
import { createRuntimeBrowserClient } from '../../tools/runtime-browser-client';
import { builtInThemes } from '../../packages/theme/src/theme';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { openKnowledge, closeInspector, openSavedCard, fromList } from './inspector-knowledge';
import { anHourLater } from './journeys/fixture';
import { colouringAbility, mainLink, named, stateOf } from './words';

test('Inspector related words refresh native states without transferring Knowledge or losing its source @inspector @knowledge @material @reader', async ({ page }, info) => {
  test.setTimeout(180_000);
  const backend = await startRuntimeBrowserQa({
    profile: info.outputPath('native-profile'),
  });
  const client = createRuntimeBrowserClient(backend);
  const packageId = 'org.mlearn.english';
  try {
    // Given an actual package analysis, source-selected Inspector and saved
    // Material, not fabricated relations or a renderer-owned Knowledge fixture.
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/');
    await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*English/ }).click();
    await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
    const document = await client.openDocument(resolve('tests/fixtures/reader/graph-navigation.txt'), packageId);
    await page.goto(`/reader?id=${document.source.id}`);
    const trigger = page.getByTestId('reader-document-ready').getByRole('button', { name: 'run: untracked', exact: true });
    await trigger.click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Capture run', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    const materials = await client.materials({
      after: null, query: '', sourceId: document.source.id, includeExcluded: true,
    });
    expect(materials.items).toHaveLength(1);
    const targetId = materials.items[0].content.targetId;
    if (!targetId) throw new Error('Native capture did not retain its inspected target');
    expect(targetId).toBe('wordnet:run');
    const capability = await colouringAbility(client, packageId);
    const word = named(packageId, targetId);
    const root = await client.lookUp(word);
    const link = mainLink(root, capability.id);
    const first = await client.related({ met: word, after: null });
    expect(first.next).not.toBeNull();
    const bridge = first.bridges[0];
    const near = first.related.find(({ item }) => item.links.some(value => bridge.to.startsWith(`${value.link}>`)));
    const other = first.related.find(({ item }) => item.item !== near?.item.item);
    if (!near || !other) throw new Error('The first page needs two related words');
    const nearWord = named(packageId, near.item.item);
    const reasons = first.bridges.filter(value => value.to === bridge.to).length;
    await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
    await inspector.getByRole('button', { name: 'Related', exact: true }).click();
    const graph = inspector.getByTestId('related-details');
    await expect(graph.getByTestId('related-item')).toHaveCount(first.bridges.length);
    await expect(graph.getByTestId('related-reason').first()).toContainText(bridge.label);
    await expect(graph.getByText('Known', { exact: true })).toHaveCount(0);

    // When the same Inspector saves a tap, its already-open related words are
    // read again, so what was said about one of them elsewhere shows as well.
    await client.tap(client.prepareTap(nearWord, bridge.to, 'known', fromList));
    await openKnowledge(inspector);
    await inspector.getByRole('button', { name: capability.label, exact: true }).click();
    await inspector.getByRole('button', { name: `Claim ${capability.label} known`, exact: true }).click();
    await expect(inspector.getByRole('button', { name: `Claim ${capability.label} known`, exact: true })).toHaveAttribute('aria-pressed', 'true');
    await expect(graph.getByText('Known', { exact: true })).toHaveCount(reasons);
    const changed = await client.related({ met: word, after: null });
    expect(changed.center.states).toEqual([{ link, state: 'known' }]);
    expect(changed.related.flatMap(({ states }) => states)).toEqual([{ link: bridge.to, state: 'known' }]);
    await openKnowledge(inspector);

    // Delay only a real native receipt. Stop must cancel that exact handle,
    // preserve the displayed page/source, and admit an explicit replacement.
    let holdGraph = true;
    let heldId: string | undefined;
    let entered = () => {};
    let release = () => {};
    let completion: Promise<void> | null = null;
    const admitted = new Promise<void>(resolve => { entered = resolve; });
    const held = new Promise<void>(resolve => { release = resolve; });
    await page.route(`${backend.url}/invoke`, async route => {
      const invocation = route.request().postDataJSON();
      if (!holdGraph || invocation.command !== 'execute_bounded_read'
        || JSON.parse(invocation.args.request).type !== 'related') {
        await route.continue(); return;
      }
      if (typeof invocation.args.id !== 'string') throw new Error('Related read has no native handle');
      holdGraph = false; heldId = invocation.args.id;
      const response = await route.fetch();
      entered(); await held; await route.fulfill({ response });
    });
    try {
      await graph.getByRole('button', { name: 'Refresh', exact: true }).click();
      await admitted;
      completion = page.waitForResponse(response => response.url() === `${backend.url}/invoke`
        && response.request().postDataJSON().command === 'execute_bounded_read'
        && response.request().postDataJSON().args.id === heldId)
        .then(async response => { await response.finished(); });
      const cancelled = page.waitForResponse(response => response.url() === `${backend.url}/invoke`
        && response.request().postDataJSON().command === 'cancel_bounded_read'
        && response.request().postDataJSON().args.id === heldId);
      await graph.getByRole('button', { name: 'Stop', exact: true }).click();
      expect((await cancelled).ok()).toBe(true);
      await expect(graph.getByText('Stopped.', { exact: true })).toBeVisible();
      await expect(graph.getByTestId('related-item')).toHaveCount(first.bridges.length);
      expect(new URL(page.url()).searchParams.get('id')).toBe(document.source.id);
      expect((await client.resumeDocument(document.source.id)).source.id).toBe(document.source.id);
      await page.screenshot({ path: info.outputPath('graph-native-stopped-1080.png') });
      await page.setViewportSize({ width: 390, height: 900 });
      await page.screenshot({ path: info.outputPath('graph-native-stopped-390.png') });
      await page.setViewportSize({ width: 1080, height: 900 });
      await client.tap(client.prepareTap(nearWord, bridge.to, 'unknown', fromList));
      await graph.getByRole('button', { name: 'Refresh', exact: true }).click();
      await expect(graph.getByRole('button', { name: 'Stop', exact: true })).toHaveCount(0);
      await expect(graph.getByText('Unknown', { exact: true })).toHaveCount(reasons);
      release();
      await completion;
      await expect(graph.getByText('Unknown', { exact: true })).toHaveCount(reasons);
      await client.tap(client.prepareTap(nearWord, bridge.to, 'known', fromList));
      await graph.getByRole('button', { name: 'Refresh', exact: true }).click();
      await expect(graph.getByText('Known', { exact: true })).toHaveCount(reasons);
    } finally {
      release();
      await completion;
      await page.unroute(`${backend.url}/invoke`);
    }

    // Then deeper inspection and Return preserve the source/active target
    // distinction, and restarting the native host retains only what was said.
    await graph.getByRole('button', {
      name: `Inspect ${other.item.shown[0].v}`, exact: true,
    }).first().click();
    await expect(inspector.getByRole('button', { name: 'Back to run', exact: true })).toBeFocused();
    await expect(inspector.getByTestId('knowledge-state')).toHaveCount(0);
    await expect(inspector.getByText('In text: run', { exact: true })).toBeVisible();
    await inspector.getByRole('button', { name: 'Back to run', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'Related', exact: true })).toBeFocused();
    await expect(graph.getByText('Known', { exact: true })).toHaveCount(reasons);
    await closeInspector(page);
    await expect(page.getByTestId('reader-document-ready').getByRole('button', { name: /^run:/ })).toBeFocused();
    await backend.crashRestart();
    expect(stateOf(await client.lookUp(word), link)).toBe('known');
    expect((await client.lookUp(nearWord)).states).toEqual([{ link: bridge.to, state: 'known' }]);
    expect((await client.lookUp(named(packageId, other.item.item))).states).toEqual([]);
    expect((await client.materials({
      after: null, query: '', sourceId: document.source.id, includeExcluded: true,
    })).items[0].content).toMatchObject({
      targetId, phrase: 'run', source: { sourceId: document.source.id },
    });
    for (const theme of builtInThemes) {
      await client.saveTheme(theme, (await client.snapshot()).revision);
      await page.goto(`/reader?id=${document.source.id}`);
      await page.getByTestId('reader-document-ready').getByRole('button', { name: 'run: known', exact: true }).click();
      await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
      await inspector.getByRole('button', { name: 'Related', exact: true }).click();
      await expect(graph.getByText('Known', { exact: true })).toHaveCount(reasons);
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await graph.evaluate(element => element.scrollIntoView({ block: 'start' }));
        await expect(graph.getByRole('button', { name: 'Sources', exact: true })).toBeInViewport();
        await expect(graph.getByText(root.item.attribution, { exact: true })).toHaveCount(0);
        await page.screenshot({ path: info.outputPath(`graph-${theme.id}-${width}-top.png`) });
        await graph.getByRole('button', { name: 'Sources', exact: true }).click();
        const identity = graph.getByText(root.item.attribution, { exact: true }).first();
        await identity.scrollIntoViewIfNeeded();
        await expect(identity).toBeVisible();
        await page.screenshot({ path: info.outputPath(`graph-${theme.id}-${width}-sources.png`) });
        await graph.getByRole('button', { name: 'Sources', exact: true }).click();
        await graph.getByRole('button', { name: 'More', exact: true }).scrollIntoViewIfNeeded();
        await expect(graph.getByRole('button', { name: 'More', exact: true })).toBeInViewport();
        const bounds = await inspector.boundingBox();
        if (!bounds) throw new Error('Inspector has no rendered bounds');
        expect(bounds.x).toBeGreaterThanOrEqual(0);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(width);
        await page.screenshot({ path: info.outputPath(`graph-${theme.id}-${width}.png`) });
      }
      await page.keyboard.press('Escape');
      await expect(inspector).toHaveCount(0);
    }
  } finally {
    await backend.close();
  }
});

test('packaged characters retain their identity from Knowledge through Material and scheduled Review @inspector @knowledge @material @practice @review', async ({ page }, info) => {
  test.setTimeout(1_650_000);
  page.setDefaultTimeout(30_000);
  const backend = await startRuntimeBrowserQa({ profile: info.outputPath('character-profile') });
  const client = createRuntimeBrowserClient(backend);
  const packageId = 'org.mlearn.japanese';
  const targetId = 'kanjidic:6a4b';
  const failures: unknown[] = [];
  try {
    // Given the authenticated, pinned package and a freshly prepared real
    // catalog, all character data and capabilities come from that package.
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/');
    await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*Japanese/ }).click();
    await expect(page.getByLabel(/^Japanese.* installed$/)).toBeVisible();
    const description = await client.describeLanguage(packageId);
    const kind = description.catalog?.kinds.find(value => value.id === `${packageId}:character`);
    if (!kind) throw new Error('The pinned Japanese package does not declare its character catalog');
    await page.goto(`/knowledge?packageId=${packageId}`);
    const preparationStarted = performance.now();
    // Full-package ingestion is a cold setup operation, not a UI publication
    // deadline: the retained native baseline already takes 278s for JMdict, and slow
    // hosted runners needed 740s to more than 900s (52992070027) for the same code. M12 waits as long.
    // Subscribe before admission and retain the unchanged visible-count check
    // after the real native receipt, without sleeping or polling for progress.
    const [preparationResponse] = await Promise.all([
      page.waitForResponse(response => {
        if (response.url() !== `${backend.url}/invoke` || response.request().method() !== 'POST')
          return false;
        const envelope: unknown = response.request().postDataJSON();
        if (envelope === null || typeof envelope !== 'object' || !('args' in envelope))
          return false;
        const args = envelope.args;
        if (args === null || typeof args !== 'object' || !('request' in args) || typeof args.request !== 'string')
          return false;
        const request: unknown = JSON.parse(args.request);
        return request !== null && typeof request === 'object'
          && 'type' in request && request.type === 'prepare_collection';
      }, { timeout: 1_500_000 }),
      page.getByRole('button', { name: 'Prepare Knowledge collection', exact: true }).click(),
    ]);
    expect(preparationResponse.ok()).toBe(true);
    await expect(page.getByText('231,775 entries', { exact: true })).toBeVisible({ timeout: 120_000 });
    await info.attach('character-catalog.json', {
      body: JSON.stringify({ packageId, preparationMs: performance.now() - preparationStarted }),
      contentType: 'application/json',
    });
    const character = await client.lookUp(named(packageId, targetId));
    const near = await client.related({ met: named(packageId, targetId), after: null });
    // Strokes, codes and components are facts of the character itself. Only words lead to characters.
    expect(near.bridges).toEqual([]);
    expect(character.item.facts.length).toBeGreaterThan(0);

    for (const theme of builtInThemes) {
      await client.saveTheme(theme, (await client.snapshot()).revision);
      for (const width of [1080, 390]) {
        await page.setViewportSize({ width, height: 900 });
        await page.goto(`/knowledge?packageId=${packageId}`);
        if (width < 700) await page.getByRole('button', { name: 'View options', exact: true }).click();
        await page.getByRole('combobox', { name: /^Knowledge entity kind:/ }).click();
        await page.getByRole('option', { name: kind.label, exact: true }).click();
        await expect(page.getByText('13,108 entries', { exact: true })).toBeVisible();
        await page.getByRole('combobox', { name: /^Knowledge layout:/ }).click();
        await page.getByRole('option', { name: 'Grid', exact: true }).click();
        expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(width);
        await page.screenshot({ path: info.outputPath(`characters-${theme.id}-${width}-grid.png`) });
        await page.getByRole('textbox', { name: 'Search Knowledge', exact: true }).fill('橋');
        await page.getByRole('button', { name: 'Search', exact: true }).click();
        const trigger = page.getByRole('button', { name: /^橋:/ });
        await trigger.click();
        const inspector = page.getByTestId('inspector-panel');
        await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
        await inspector.getByRole('button', { name: 'Related', exact: true }).click();
        const graph = inspector.getByTestId('related-details');
        await expect(graph.getByTestId('related-item')).toHaveCount(0);
        await expect(graph.getByText('Strokes: 16', { exact: true }).first()).toBeVisible();
        await graph.getByText('Strokes: 16', { exact: true }).first().scrollIntoViewIfNeeded();
        await page.screenshot({ path: info.outputPath(`characters-${theme.id}-${width}-graph.png`) });
        await graph.evaluate(element => element.scrollIntoView({ block: 'start' }));
        await graph.getByRole('button', { name: 'Sources', exact: true }).click();
        await expect(graph.getByText(character.item.attribution, { exact: true }).first()).toBeVisible();
        await page.screenshot({ path: info.outputPath(`characters-${theme.id}-${width}-sources.png`) });
        await closeInspector(page);
        await expect(trigger).toBeFocused();
      }
    }

    // When a learner captures one character, the ordinary Material and Review
    // UI must consume that exact target, not a same-spelled dictionary entry.
    await page.getByRole('combobox', { name: /^Knowledge layout:/ }).click();
    await page.getByRole('option', { name: 'List', exact: true }).click();
    await page.getByRole('button', { name: /^橋:/ }).click();
    const inspector = page.getByTestId('inspector-panel');
    await inspector.getByRole('button', { name: 'Capture 橋', exact: true }).click();
    await expect(inspector.getByRole('button', { name: 'mLearn card', exact: true })).toBeVisible();
    const materials = await client.materials({ after: null, query: '', sourceId: null, includeExcluded: true });
    expect(materials.items).toHaveLength(1);
    const material = materials.items[0];
    if (!material) throw new Error('Character capture did not retain its Material');
    expect(material.content).toMatchObject({ packageId, targetId, phrase: '橋', source: null });
    await openSavedCard(inspector);
    await expect(page.getByRole('heading', { name: 'Edit Material', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Close editor', exact: true }).click();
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
    if (!started) throw new Error('Scheduled character Review did not retain its session');
    expect(started.state).toBe('active');
    if (started.encounter === null) {
      await page.getByRole('button', { name: 'Next', exact: true }).click();
    }
    await expect(page.getByTestId('review-cue')).toBeVisible();

    // Then the genuine package probe is bound to the captured Material, and
    // interruption/restart resumes its original encounter without a new claim.
    const session = await client.reviewSession(started.id);
    if (!session.encounter || !('materialId' in session.encounter))
      throw new Error('Scheduled character Review did not admit a Material encounter');
    expect(session.mode.kind).toBe('finite');
    expect(session.encounter.materialId).toBe(material.id);
    expect(session.encounter.packageId).toBe(packageId);
    expect(session.encounter.source).toBeNull();
    expect(session.encounter.targets.some(value => value.ability !== null
      && character.item.links.some(({ link }) => value.link.startsWith(`${link}>`)))).toBe(true);
    await page.getByRole('button', { name: 'Reveal', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    await expect(page.getByTestId('review-cue')).toContainText('橋');
    await page.screenshot({ path: info.outputPath('character-scheduled-review.png') });
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await backend.crashRestart();
    await page.reload();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Resume', exact: true }).click();
    await expect(page.getByTestId('review-answer')).toBeVisible();
    const resumed = await client.reviewSession(session.id);
    if (!resumed.encounter || !('materialId' in resumed.encounter))
      throw new Error('Resumed character Review did not retain its Material encounter');
    expect(resumed.encounter.id).toBe(session.encounter.id);
    expect(resumed.encounter.materialId).toBe(material.id);
    expect((await client.lookUp(named(packageId, targetId))).states).toEqual([]);
    expect(backend.metadata().providerRequests).toBe(0);
    await page.getByRole('button', { name: 'Pause', exact: true }).click();
    await expect(page.getByText('Review paused', { exact: true })).toBeVisible();
  } catch (error) {
    failures.push(error);
  } finally {
    // A failed UI assertion must not leave its real preparation running or
    // have its original error replaced by the native shutdown deadline.
    try {
      const preparation = await client.currentCollectionPreparation();
      if (preparation?.phase === 'preparing' || preparation?.phase === 'cancelling')
        await client.cancelCollectionPreparation(preparation.command.commandId);
    } catch (error) {
      failures.push(error);
    }
    try {
      await backend.close();
    } catch (error) {
      failures.push(error);
    }
  }
  if (failures.length === 1) throw failures[0];
  if (failures.length > 1)
    throw new AggregateError(failures, 'Character workflow and native cleanup failed', { cause: failures[0] });
});
