/// <reference types="node" />
import { test, expect } from '@playwright/test';
import { randomUUID } from 'node:crypto';
import { writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { createRuntimeClient } from '@mlearn/runtime-client';
import { startRuntimeBrowserQa, attachRuntimeBrowserQa } from '../../tools/runtime-browser-qa.mjs';
import { closeInspector } from './inspector-knowledge';

// The browser substitutes only the host transport. Profile mutations, signed
// package installation, language execution, jobs and traces run in real Rust.
// The external text provider is controlled; native window/media/clipboard are
// deliberately not claimed by this suite.
test('Messenger directory search preserves touch targets and compact desktop layout @messenger', async ({ page }, info) => {
  const backend = await startRuntimeBrowserQa({
    profile: `.mlearn/m03-m07/m07-messenger/search-${randomUUID()}`,
  });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    await page.goto('/messenger');
    await expect(page.getByText('No conversations.', { exact: true })).toBeVisible();
    const start = page.getByRole('button', { name: 'Start a conversation', exact: true });
    await start.click();
    const editor = page.getByRole('dialog', { name: 'New conversation', exact: true });
    await expect(editor).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(editor).toBeHidden();
    await page.getByRole('button', { name: 'People', exact: true }).click();
    await page.getByRole('button', { name: 'New person', exact: true }).click();
    const person = page.getByRole('dialog', { name: 'New person', exact: true });
    await person.getByRole('textbox', { name: 'Name', exact: true }).fill('Reading partner');
    await person.getByRole('textbox', { name: 'Description', exact: true }).fill('Discuss the current book.');
    await person.getByRole('button', { name: 'Save person', exact: true }).click();
    await expect(person).toBeHidden();
    for (const width of [390, 1080]) {
      await page.setViewportSize({ width, height: 844 });
      for (const tab of ['Chats', 'People']) {
        await page.getByRole('button', { name: tab, exact: true }).click();
        const search = page.getByRole('textbox', {
          name: tab === 'Chats' ? 'Search conversations and history' : 'Search People', exact: true,
        });
        await search.fill('query');
        await expect(search).toHaveValue('query');
        if (tab === 'Chats') await expect(page.getByText('No matching conversations.', { exact: true })).toBeVisible();
        const bounds = await search.boundingBox();
        if (!bounds) throw new Error('Directory search has no layout bounds');
        expect(bounds.x).toBeGreaterThanOrEqual(0);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(width);
        expect(bounds.height).toBeGreaterThanOrEqual(width < 720 ? 44 : 32);
        if (width >= 720) expect(bounds.height).toBeLessThan(44);
        await search.fill('');
        await expect(search).toHaveAttribute('placeholder', 'Search');
        if (tab === 'People') {
          const savedPerson = page.getByRole('button', { name: 'Reading partner', exact: true });
          await expect(savedPerson).toBeVisible();
          await expect(savedPerson).toContainText('Discuss the current book.');
          const row = await savedPerson.boundingBox();
          if (!row) throw new Error('Saved person has no layout bounds');
          expect(row.height).toBeGreaterThanOrEqual(44);
          expect(row.x + row.width).toBeLessThanOrEqual(width);
        }
        await page.screenshot({ path: info.outputPath(`directory-search-${tab}-${width}.png`) });
      }
    }
  } finally {
    await backend.close();
  }
});

test('normal Messenger UI consumes actual native content and prepared language on desktop and phone @messenger @home @settings @inspector @material @review @reader', async ({ page }, info) => {
  test.setTimeout(120_000);
  const backend = await startRuntimeBrowserQa({
    profile: `.mlearn/m03-m07/m07-messenger/browser-${randomUUID()}`,
  });
  try {
    await attachRuntimeBrowserQa(page, backend.url);
    // Exercise the real macOS overlay-chrome reservation on every CI host.
    await page.addInitScript(() => Object.defineProperty(navigator, 'platform', { value: 'MacIntel' }));
    // The Rust browser harness has no window. Model a windowed Mac, including
    // the resize subscription, without intercepting any runtime commands.
    await page.route(`${backend.url}/invoke`, async route => {
      const { command, args } = route.request().postDataJSON();
      if (command === 'plugin:window|is_fullscreen') return route.fulfill({ json: { value: false } });
      if (command === 'plugin:event|listen' && args.event === 'tauri://resize')
        return route.fulfill({ json: { value: args.handler } });
      await route.fallback();
    });
    await page.addInitScript(() => {
      const request = window.requestIdleCallback.bind(window);
      const cancel = window.cancelIdleCallback.bind(window);
      const pending = new Map<number, { readonly callback: IdleRequestCallback; readonly deadline: IdleDeadline }>();
      let held = false;
      window.requestIdleCallback = (callback, options) => {
        const handle = request(deadline => {
          if (held) pending.set(handle, { callback, deadline });
          else callback(deadline);
        }, options);
        return handle;
      };
      window.cancelIdleCallback = handle => { pending.delete(handle); cancel(handle); };
      window.addEventListener('mlearn-test:hold-idle', () => { held = true; });
      window.addEventListener('mlearn-test:release-idle', () => {
        held = false;
        const work = [...pending.values()];
        pending.clear();
        for (const item of work) item.callback(item.deadline);
      });
    });
    await page.setViewportSize({ width: 1212, height: 872 });
    await page.goto('/');
    await page.getByRole('button', { name: 'Get language packages', exact: true }).click();
    await page.getByRole('button', { name: 'Check for packages', exact: true }).click();
    await page.getByRole('button', { name: /^Install .*English/ }).click();
    await expect(page.getByLabel(/^English.* installed$/)).toBeVisible();
    const document = JSON.parse(await backend.invoke('runtime_execute', {
      request: JSON.stringify({ type: 'open_document',
        path: resolve('tests/fixtures/reader/continuity.txt'), packageId: 'org.mlearn.english' }),
    }));
    expect(document.type).toBe('document');
    await page.goto('/');
    // Continuation is one source action, separate from opening another document.
    await page.getByRole('button', { name: 'Continue continuity', exact: true }).click();
    await expect(page.getByRole('heading', { name: 'continuity', exact: true })).toBeVisible();
    await page.goto('/');
    for (const width of [1080, 390]) {
      await page.setViewportSize({ width, height: 844 });
      for (const name of ['read', 'watch', 'conversation', 'review']) {
        const action = page.getByTestId(`home-open-${name}`);
        await action.scrollIntoViewIfNeeded();
        await expect(action).toBeInViewport({ ratio: 1 });
        const bounds = await action.boundingBox();
        if (!bounds) throw new Error('Home activity action has no layout bounds');
        expect(bounds.x).toBeGreaterThanOrEqual(0);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(width);
        expect(bounds.height).toBeGreaterThanOrEqual(width < 700 ? 44 : 24);
      }
      await page.screenshot({ path: info.outputPath(`home-actions-${width}.png`) });
    }
    await page.getByRole('button', { name: 'Review', exact: true }).click();
    await expect(page.getByRole('button', { name: 'Home', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    const messengerActivity = page.getByRole('button', { name: 'Conversation', exact: true });
    await expect(messengerActivity).toBeVisible();
    await messengerActivity.focus();
    await expect(messengerActivity).toBeFocused();
    await messengerActivity.click();
    await expect(page.getByRole('button', { name: 'People', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Home', exact: true }).click();
    await page.getByRole('button', { name: 'Conversation', exact: true }).click();
    await page.setViewportSize({ width: 1212, height: 872 });
    await page.getByRole('button', { name: 'People', exact: true }).click();
    await page.getByRole('button', { name: 'New person', exact: true }).click();
    const person = page.getByRole('dialog', { name: 'New person', exact: true });
    await person.getByRole('textbox', { name: 'Name', exact: true }).fill('Coach');
    await person.getByRole('textbox', { name: 'Description', exact: true }).fill('Give a short reply in English.');
    await person.getByRole('button', { name: 'Save person', exact: true }).click();
    await expect(person).toBeHidden();
    await page.getByRole('button', { name: 'Message', exact: true }).click();
    await page.getByRole('button', { name: 'Open conversation', exact: true }).click();
    await page.getByRole('button', { name: 'Chats', exact: true }).click();
    await page.getByRole('button', { name: 'Conversation actions', exact: true }).click();
    await page.getByRole('button', { name: 'Provider', exact: true }).click();
    const provider = page.getByRole('dialog', { name: 'Conversation provider', exact: true });
    await provider.getByRole('textbox', { name: 'Chat completions endpoint', exact: true }).fill(`${backend.url}/v1`);
    await provider.getByRole('textbox', { name: 'Model', exact: true }).fill('fixture-local');
    const savedProvider = page.waitForResponse(response => {
      if (response.url() !== `${backend.url}/invoke` || response.request().method() !== 'POST') return false;
      const payload = response.request().postDataJSON();
      return typeof payload.args?.request === 'string'
        && JSON.parse(payload.args.request).command?.action === 'save_provider_settings';
    });
    await provider.getByRole('button', { name: 'Save endpoint and model', exact: true }).click();
    const saved = await (await savedProvider).json();
    expect(JSON.parse(saved.value)).toMatchObject({
      type: 'conversation', result: { kind: 'provider_settings', settings: {
        endpoint: `${backend.url}/v1`, model: 'fixture-local',
      } },
    });
    await expect(provider.getByRole('button', { name: 'Save endpoint and model', exact: true })).toBeEnabled();
    await provider.getByRole('button', { name: 'Close', exact: true }).click();
    await page.getByRole('button', { name: 'Conversation actions', exact: true }).click();
    const composer = page.getByRole('textbox', { name: 'Message', exact: true });
    const emptySize = await composer.boundingBox();
    if (!emptySize) throw new Error('Message composer has no visible bounds');
    const watchHeight = (grow: boolean) => composer.evaluateHandle((node, { baseline, grow }) => {
      let timer: ReturnType<typeof setTimeout>;
      let observer: ResizeObserver;
      const changed = new Promise<number | null>(resolve => {
        const finish = (height: number | null) => { observer.disconnect(); clearTimeout(timer); resolve(height); };
        observer = new ResizeObserver(() => {
          const height = node.getBoundingClientRect().height;
          if (grow ? height > baseline + 1 : height <= baseline + 1) finish(height);
        });
        observer.observe(node);
        timer = setTimeout(() => finish(null), 5000);
      });
      return { changed };
    }, { baseline: emptySize.height, grow });
    const growing = await watchHeight(true);
    await composer.fill('First line\nSecond line\nThird line');
    expect(await growing.evaluate(value => value.changed)).not.toBeNull();
    await growing.dispose();
    const shrinking = await watchHeight(false);
    await composer.fill('Say a short sentence.');
    expect(await shrinking.evaluate(value => value.changed)).not.toBeNull();
    await shrinking.dispose();
    // Visible completed messages must become inspectable while idle work is busy.
    await page.evaluate(() => window.dispatchEvent(new Event('mlearn-test:hold-idle')));
    await page.getByRole('button', { name: 'Send', exact: true }).click();
    await expect(page.getByTestId('conversation-history').getByText('Children walked home.', { exact: true })).toBeVisible();
    const showAnalysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
    try {
      await expect(showAnalysis).toBeEnabled();
    } finally {
      await page.screenshot({ path: info.outputPath('messenger-analysis-with-idle-held.png') });
      await page.evaluate(() => window.dispatchEvent(new Event('mlearn-test:release-idle')));
    }
    expect(backend.metadata().counts['conversation:analyze_visible_messages']).toBeGreaterThan(0);
    await showAnalysis.click();
    const child = page.getByRole('button', { name: 'Children: untracked', exact: true });
    await expect(child).toBeVisible();
    expect(backend.metadata().providerRequests).toBe(1);
    await page.screenshot({ path: info.outputPath('messenger-desktop.png') });
    await child.click();
    const inspector = page.getByTestId('inspector-panel');
    await expect(inspector.getByText('child', { exact: true }).first()).toBeVisible();
    await expect(inspector.getByRole('button', { name: 'Inspect', exact: true })).toHaveAttribute('aria-expanded', 'false');
    await expect(inspector.getByText('In text: Children', { exact: true })).toBeVisible();
    // A wide window keeps the Inspector in the conversation pane, clear of the 300 px chat list.
    const viewport = page.viewportSize();
    const panel = await inspector.boundingBox();
    if (viewport && viewport.width >= 760) expect(panel?.x ?? 0).toBeGreaterThanOrEqual(300);
    await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
    const alternatives = inspector.getByRole('button', { name: /^Dictionary alternatives \(/ });
    const alternativeLabel = await alternatives.getByText(/^Dictionary alternatives \(/).boundingBox();
    const alternativeIcon = await alternatives.locator('svg').boundingBox();
    if (!alternativeLabel || !alternativeIcon) throw new Error('Dictionary alternative disclosure is not visible');
    expect(alternativeIcon.x + alternativeIcon.width).toBeLessThanOrEqual(alternativeLabel.x);
    expect(alternativeLabel.x - alternativeIcon.x - alternativeIcon.width).toBeLessThan(alternativeLabel.width / 4);
    await page.screenshot({ path: info.outputPath('messenger-desktop-inspector.png') });
    // Message inspection must retain readable lexical copy over bright content. The message itself stays
    // in view above the Inspector, so the caption measured is the source form.
    await expect(inspector.getByText('Children walked home.', { exact: true })).toHaveCount(0);
    const captionContrast = await inspector.getByText('In text: Children', { exact: true }).evaluate(caption => {
      const panel = caption.closest('[data-testid="inspector-panel"]');
      if (!panel) throw new Error('Inspector caption has no rendered panel');
      const bounds = panel.getBoundingClientRect();
      const material = Array.from(panel.children).find(child => {
        const box = child.getBoundingClientRect();
        return getComputedStyle(child).pointerEvents === 'none'
          && box.width >= bounds.width - 2 && box.height >= bounds.height - 2;
      });
      if (!material) throw new Error('Inspector has no full-size material backing');
      const foreground = getComputedStyle(caption).color.match(/[\d.]+/g)?.map(Number);
      const background = getComputedStyle(material).backgroundColor.match(/[\d.]+/g)?.map(Number);
      if (!foreground || !background || foreground.length < 3 || background.length < 3)
        throw new Error('Inspector colors are not measurable');
      const alpha = background[3] ?? 1;
      const luminance = (channels: number[]) => channels.slice(0, 3).map(value => {
        const channel = value / 255;
        return channel <= 0.04045 ? channel / 12.92 : ((channel + 0.055) / 1.055) ** 2.4;
      }).reduce((sum, value, index) => sum + value * [0.2126, 0.7152, 0.0722][index], 0);
      const ink = luminance(foreground);
      const surface = luminance(background.slice(0, 3).map(value => value * alpha + 255 * (1 - alpha)));
      return (Math.max(ink, surface) + 0.05) / (Math.min(ink, surface) + 0.05);
    });
    expect(captionContrast).toBeGreaterThanOrEqual(4.5);
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(inspector).toBeInViewport({ ratio: 1 });
    await expect(inspector.getByRole('button', { name: /^Close Inspect/ })).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: info.outputPath('messenger-phone-inspector.png') });
    await page.setViewportSize({ width: 1212, height: 872 });
    await closeInspector(page);
    await page.setViewportSize({ width: 390, height: 844 });
    const narrowBack = await page.getByRole('button', { name: 'Chats and People', exact: true }).boundingBox();
    if (!narrowBack) throw new Error('Narrow conversation navigation has no visible bounds');
    expect(narrowBack.x).toBeGreaterThanOrEqual(80);
    await expect(composer).toBeInViewport();
    await expect(page.getByRole('button', { name: 'Send', exact: true })).toBeInViewport();
    await page.screenshot({ path: info.outputPath('messenger-phone.png') });
    // Given: the existing native conversation and its analyzed message source.
    const client = createRuntimeClient({
      commandId: randomUUID,
      execute: request => backend.invoke('runtime_execute', { request }),
    });
    const chats = await client.conversations();
    const coach = chats.items.find(chat => chat.title === 'Coach');
    if (!coach) throw new Error('Actual Coach conversation is missing');
    const historyBefore = await client.conversationMessages(coach.id);
    const reply = historyBefore.items.find(message => message.role === 'assistant' && message.text === 'Children walked home.');
    if (!reply) throw new Error('Actual assistant message source is missing');
    const sourceBefore = await client.analyzeVisibleMessages(coach.id, [{ id: reply.id, revision: reply.revision }]);
    const restorationReceipts = [];
    for (const width of [1212, 390]) {
      await page.setViewportSize({ width, height: 872 });
      if (width === 390) await page.getByRole('button', { name: 'Chats and People', exact: true }).click();
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      await page.getByRole('button', { name: 'Material', exact: true }).click();
      const materialSearch = page.getByRole('textbox', { name: 'Search Material', exact: true });
      const materialDraft = `M10 Messenger return ${width} unsubmitted Material search`;
      await materialSearch.fill(materialDraft);
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      await page.getByRole('button', { name: 'Conversation', exact: true }).click();
      await page.getByRole('button', { name: 'Coach', exact: true }).click();
      await expect(composer).toBeEnabled();
      const draftBefore = await client.conversationDraft(coach.id);
      const messageDraft = `M10 Messenger return ${width} unsent message`;
      await composer.fill(messageDraft);
      // When: Home checkpoints the unsent draft, then its Material action
      // revisits the retained management surface without a reload.
      const persisted = page.waitForResponse(response => {
        if (response.url() !== `${backend.url}/invoke` || response.request().method() !== 'POST') return false;
        const payload = response.request().postDataJSON();
        if (typeof payload.args?.request !== 'string') return false;
        const request = JSON.parse(payload.args.request);
        return request.type === 'conversation' && request.command.action === 'save_draft'
          && request.command.draft.conversationId === coach.id && request.command.draft.text === messageDraft;
      });
      if (width === 390) await page.getByRole('button', { name: 'Chats and People', exact: true }).click();
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      const savedDraft = JSON.parse((await (await persisted).json()).value);
      await page.getByRole('button', { name: 'Material', exact: true }).click();
      const materialAfter = await materialSearch.inputValue();
      await page.screenshot({ path: info.outputPath(`messenger-home-material-${width}.png`) });
      const conversationAfter = await client.conversation(coach.id);
      const draftAfter = await client.conversationDraft(coach.id);
      const historyAfter = await client.conversationMessages(coach.id);
      const sourceAfter = await client.analyzeVisibleMessages(coach.id, [{ id: reply.id, revision: reply.revision }]);
      await page.getByRole('button', { name: 'Home', exact: true }).click();
      await page.getByRole('button', { name: 'Conversation', exact: true }).click();
      await page.getByRole('button', { name: 'Coach', exact: true }).click();
      await expect(composer).toBeEnabled();
      const composerAfter = await composer.inputValue();
      restorationReceipts.push({ width, materialDraft, materialAfter, messageDraft, composerAfter,
        draftBefore, savedDraft, conversationAfter, draftAfter, historyAfter, sourceAfter });
    }
    const restorationReceipt = JSON.stringify({
      transport: 'real_core_browser_adapter', profile: backend.profile, nativePid: backend.pid,
      catalog: backend.catalogUrl, coach, historyBefore, sourceBefore, restorationReceipts,
      activity: backend.metadata(),
      uiScripts: await page.locator('script[src]').evaluateAll(nodes => nodes.map(node => node.getAttribute('src'))),
    }, null, 2);
    await writeFile(info.outputPath('messenger-home-material-restoration.json'), restorationReceipt);
    await info.attach('messenger-home-material-restoration.json', {
      body: restorationReceipt, contentType: 'application/json',
    });
    // Then: the native draft/source and management presentation survive
    // independently, without another sent turn or provider request.
    for (const receipt of restorationReceipts) {
      expect(receipt.savedDraft).toMatchObject({ type: 'conversation', result: { kind: 'draft', draft: {
        conversationId: coach.id, text: receipt.messageDraft, revision: receipt.draftBefore.revision + 1,
      } } });
      expect(receipt.conversationAfter).toEqual(coach);
      expect(receipt.draftAfter).toEqual({
        ...receipt.draftBefore, text: receipt.messageDraft, revision: receipt.draftBefore.revision + 1,
      });
      expect(receipt.composerAfter).toBe(receipt.messageDraft);
      expect(receipt.historyAfter).toEqual(historyBefore);
      expect(receipt.sourceAfter).toEqual(sourceBefore);
      expect(receipt.materialAfter, `Material draft after Messenger Home at ${receipt.width}px`).toBe(receipt.materialDraft);
    }
    expect(backend.metadata().providerRequests).toBe(1);
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto('/');
    await page.getByRole('button', { name: 'Settings', exact: true }).click();
    const savedTheme = page.waitForResponse(response => {
      if (response.url() !== `${backend.url}/invoke` || response.request().method() !== 'POST') return false;
      const payload = response.request().postDataJSON();
      return typeof payload.args?.request === 'string' && JSON.parse(payload.args.request).type === 'save_theme';
    });
    await page.getByRole('combobox', { name: /^Select theme/ }).click();
    await page.getByRole('option', { name: 'Dark Quartz', exact: true }).click();
    expect(JSON.parse((await (await savedTheme).json()).value)).toMatchObject({ type: 'saved' });
    await expect(page.getByRole('combobox', { name: /^Select theme:/ })).toHaveText('Dark Quartz');
    await backend.crashRestart();
    await page.goto('/');
    await page.getByRole('button', { name: 'Conversation', exact: true }).click();
    await page.getByRole('button', { name: 'Coach', exact: true }).click();
    await expect(page.getByTestId('conversation-history').getByText('Children walked home.', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('messenger-phone-dark-restarted.png') });
    await page.setViewportSize({ width: 1212, height: 872 });
    await page.screenshot({ path: info.outputPath('messenger-desktop-dark-restarted.png') });
    const darkAnalysis = page.getByRole('button', { name: 'Show analysis', exact: true }).last();
    await expect(darkAnalysis).toBeEnabled();
    await darkAnalysis.click();
    await page.getByRole('button', { name: 'Children: untracked', exact: true }).click();
    await expect(inspector.getByText('child', { exact: true }).first()).toBeVisible();
    await expect(inspector.getByText('In text: Children', { exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('messenger-desktop-dark-inspector.png') });
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(inspector).toBeInViewport({ ratio: 1 });
    await expect(inspector.getByRole('button', { name: /^Close Inspect/ })).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: info.outputPath('messenger-phone-dark-inspector.png') });
    const snapshot = JSON.parse(await backend.invoke('runtime_execute', { request: JSON.stringify({ type: 'snapshot' }) }));
    expect(snapshot.snapshot.theme.id).toBe('mlearn.dark-quartz');
    await info.attach('native-source-and-profile.json', {
      body: JSON.stringify({ transport: 'real_core_browser_adapter', profile: backend.profile,
        nativePid: backend.pid, catalog: backend.catalogUrl, snapshot, activity: backend.metadata(),
        uiScripts: await page.locator('script[src]').evaluateAll(nodes => nodes.map(node => (node as HTMLScriptElement).src)) }, null, 2),
      contentType: 'application/json',
    });
  } finally {
    await info.attach('native-transport-final.json', {
      body: JSON.stringify({ profile: backend.profile, nativePid: backend.pid,
        activity: backend.metadata() }, null, 2),
      contentType: 'application/json',
    });
    await backend.close();
  }
});
