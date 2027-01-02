/// <reference types="node" />
import { test, expect, type Page } from '@playwright/test';
import type { DocumentAnalysisBatch, DocumentAppearance, DocumentPosition, DocumentWindow, Material, ReviewSession, SourceAnchor } from '@mlearn/contracts';
import { initialTheme } from '../../packages/theme/src/theme';
import { openSaved } from './inspector-knowledge';

const canvas = (page: Page) => page.getByTestId(/^reader-(image|document)-/);

// Real exported screens, DOM text geometry and shared controls. Only native IPC
// is substituted here; the actual parser/storage/host flows have separate tests.
const source: DocumentWindow = {
  source: {
    id: 'reader-source', title: 'Mixed source.epub', documentPath: '/profile/documents/source.epub',
    contentRevision: 'content', parserRevision: 'parser-1', format: 'epub', packageId: 'package', packageVersion: '1',
    position: null, appearance: { writingMode: 'auto', font: 'source', fontSize: 24, lineHeight: 1.6, letterSpacing: 0 },
    progression: 'rtl', totalBlocks: 4, totalPages: 0, fidelity: ['Source-authored ruby and writing modes.'],
  },
  firstOrdinal: 0,
  blocks: [
    { resource: 'chapter', id: 'opening', kind: 'h1', text: 'A small journey', readings: [], image: null, page: null, writingMode: 'vertical-rl' },
    { resource: 'chapter', id: 'seed', kind: 'p', text: '🌱 東京へ歩く。',
      readings: [{ start: 5, end: 11, text: 'とうきょう' }], image: null, page: null, writingMode: 'vertical-rl' },
    { resource: 'chapter', id: 'bridge', kind: 'p', text: 'The small bridge is quiet.',
      readings: [], image: null, page: null, writingMode: 'horizontal-tb' },
    { resource: 'chapter', id: 'image', kind: 'image', text: '', readings: [],
      image: { resourceId: 'bridge-image', alt: 'Blue bridge' }, page: null, writingMode: 'horizontal-tb' },
  ],
  previous: null, next: null,
};
const position = (blockId: string, offset = 0): DocumentPosition => ({
  parserRevision: 'parser-1', resource: 'chapter', blockId, offset,
});
const anchor: SourceAnchor = {
  sourceId: source.source.id, contentRevision: 'content', packageId: 'package', packageVersion: '1',
  text: source.blocks[1].text,
  locator: { kind: 'document', parserRevision: 'parser-1', resource: 'chapter',
    blockId: 'seed', contextStart: 0, selectionStart: 5, selectionEnd: 11 },
};
const material: Material = {
  id: 'material-tokyo', revision: 1, excluded: false, media: [],
  content: { packageId: 'package', itemId: 'tokyo', packageRevision: 'a'.repeat(64), sense: null,
    phrase: '東京', sound: 'とうきょう', meaning: 'Tokyo', context: anchor.text, notes: '',
    examples: [], attachments: [], source: anchor },
};
const batch: DocumentAnalysisBatch = {
  sourceId: source.source.id, contentRevision: 'content', parserRevision: 'parser-1',
  packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64),
  blocks: [{ resource: 'chapter', blockId: 'seed', start: 0, text: anchor.text, tokens: [
    { start: 0, end: 5, text: '🌱 ', content: { kind: 'text' } },
    { start: 5, end: 11, text: '東京', content: { kind: 'word', candidates: [{ item: 'tokyo', seen: [], link: 'tokyo/reading>sound' }] } },
    { start: 11, end: 23, text: 'へ歩く。', content: { kind: 'text' } },
  ] }],
  annotations: [{ resource: 'chapter', blockId: 'seed', tokenStart: 5, status: 'untracked' }],
};
declare global {
  interface Window {
    __readerRequests: { type: string; position: DocumentPosition | null }[];
  }
}

async function start(page: Page, reviewReturn = false, analysisFails = false) {
  await page.addInitScript(({ source, batch, material, anchor, theme, reviewReturn, analysisFails }) => {
    const state = structuredClone(source);
    const all = structuredClone(source.blocks);
    const review: ReviewSession = {
      id: 'book-review', revision: 1, mode: { kind: 'finite', limit: 1 }, state: 'active',
      completed: 0, total: 1, canUndo: false,
      encounter: {
        id: 'book-encounter', workId: 'book-work', materialId: material.id, materialRevision: material.revision,
        packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64),
        questionId: 'written', questionContractVersion: 1, direction: 'written', cue: '東京',
        answer: null, source: structuredClone(anchor), requiredMedia: null, givenAway: [], correction: false,
        parts: [{ id: 'meaning', label: 'Meaning', mnemonic: 'm', link: 'tokyo/meaning>sense', ability: null }],
        conditions: { revealed: false, timesShown: 1, scaffolds: [], delivery: 'not_required' },
      },
    };
    // The admitted encounter keeps its source after a later authored edit.
    if (reviewReturn) material.content.source = null;
    const requests: Window['__readerRequests'] = [];
    const object = (value: unknown): value is Record<string, unknown> =>
      value !== null && typeof value === 'object' && !Array.isArray(value);
    const point = (value: unknown): value is DocumentPosition => object(value)
      && typeof value.parserRevision === 'string' && typeof value.resource === 'string'
      && typeof value.blockId === 'string' && typeof value.offset === 'number' && Number.isInteger(value.offset);
    const appearance = (value: unknown): value is DocumentAppearance => object(value)
      && (value.writingMode === 'auto' || value.writingMode === 'horizontal' || value.writingMode === 'vertical')
      && (value.font === 'source' || value.font === 'serif' || value.font === 'sans')
      && typeof value.fontSize === 'number' && typeof value.lineHeight === 'number' && typeof value.letterSpacing === 'number';
    const windowAt = (location: DocumentPosition | null) => {
      const index = location ? all.findIndex(block => block.resource === location.resource && block.id === location.blockId) : 0;
      if (index < 0) throw new Error('Missing original fixture block');
      return { source: structuredClone(state.source), firstOrdinal: index, blocks: all.slice(index),
        previous: index ? { parserRevision: 'parser-1', resource: 'chapter', blockId: all[index - 1].id, offset: 0 } : null, next: null };
    };
    Object.assign(window, {
      isTauri: true, __MLEARN_MEDIA_BASE__: 'http://127.0.0.1/fixture-media/', __readerRequests: requests,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1, unregisterCallback: () => {},
        invoke: async (command: string, args: { request?: string }) => {
          if (command === 'plugin:event|listen') return 1;
          if (command === 'window_material_active') return false;
          if (command === 'cancel_source_open') return;
          if (command === 'document_image_uri') return 'data:image/svg+xml,' + encodeURIComponent(
            '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="160"><rect width="320" height="160" fill="blue"/></svg>');
          if (command !== 'runtime_execute') throw new Error(`Unexpected host action: ${command}`);
          const request: unknown = JSON.parse(args.request ?? '');
          if (!object(request) || typeof request.type !== 'string') throw new Error('Invalid fixture request');
          requests.push({ type: request.type, position: point(request.position) ? request.position : null });
          switch (request.type) {
            case 'snapshot': return JSON.stringify({ type: 'snapshot', snapshot: {
              protocolVersion: 1, revision: 1, theme, installedPackages: [
                { id: 'package', version: '1', displayName: 'Fixture language', capabilities: ['describe', 'links', 'read', 'ask', 'check'] },
              ], codePolicy: 'desktop', catalogConfigured: true,
            } });
            case 'recent_sources': return JSON.stringify({ type: 'sources', sources: [] });
            case 'recent_documents': return JSON.stringify({ type: 'documents', sources: [state.source] });
            case 'resume_document': return JSON.stringify({ type: 'document', window: windowAt(state.source.position) });
            case 'document_window':
              if (request.position !== null && !point(request.position)) throw new Error('Invalid fixture position');
              return JSON.stringify({ type: 'document', window: windowAt(request.position) });
            case 'image_reader_settings': return JSON.stringify({ type: 'image_reader_settings', sourceId: state.source.id, settings: {
              paged: false, fit: 'contain', paired: false, firstPageSingle: true, collate: false, direction: 'rtl', showOverlay: true, showAnnotations: true } });
            case 'document_contents': return JSON.stringify({ type: 'document_contents', page: {
              sourceId: state.source.id, parserRevision: 'parser-1', items: all.map(block => ({
                name: { kind: 'text', text: block.text }, position: { parserRevision: 'parser-1', resource: block.resource, blockId: block.id, offset: 0 },
              })), nextOffset: null,
            } });
            case 'analyze_document': return analysisFails
              ? JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } })
              : JSON.stringify({ type: 'document_analysis', batch });
            case 'document_resource': return JSON.stringify({ type: 'document_resource', location: {
              sourceId: state.source.id, resourceId: 'bridge-image', path: '/profile/document-assets/bridge.svg',
              mimeType: 'image/svg+xml', byteLength: 145,
            } });
            case 'checkpoint_document':
              if (!object(request.checkpoint) || !point(request.checkpoint.position)
                || !appearance(request.checkpoint.appearance)) throw new Error('Invalid fixture checkpoint');
              state.source.position = request.checkpoint.position;
              state.source.appearance = request.checkpoint.appearance;
              return JSON.stringify({ type: 'document', window: windowAt(state.source.position) });
            case 'describe_language': return JSON.stringify({ type: 'language', description: {
              language: 'fixture', label: 'Fixture language', attribution: 'Fixture dictionary',
              channels: [{ id: 'text', label: 'Text', unit: 'text' }], situations: [],
              kinds: [{ id: 'spoken', label: 'Reading', ends: [{ end: 'form', label: 'Form' }, { end: 'sound', label: 'Sound' }] }],
              abilities: [{ id: 'reading', label: 'Reading', kind: 'spoken', end: 'sound' }] } });
            case 'look_up': return JSON.stringify({ type: 'item', item: {
              packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64), states: [], said: [], meant: [{ reading: 'tokyo/reading>sound' }],
              sounds: { shown: 'とうきょう', reading: 'とうきょう', spoken: 'とうきょう' },
              item: { item: 'tokyo', label: 'noun', shown: [{ ch: 'text', v: '東京' }, { ch: 'sound', v: 'とうきょう' }],
                links: [{ link: 'tokyo/reading', kind: 'spoken', ends: {} }], main: { reading: 'tokyo/reading>sound' },
                senses: [{ dot: 'sense:noun', heading: 'noun', labels: ['noun'], texts: ['Tokyo'], examples: [], notes: [], language: 'en', from: null }], attribution: 'Fixture dictionary' } } });
            case 'item_summaries': return JSON.stringify({ type: 'item_summaries', packageId: request.packageId,
              packageRevision: request.packageRevision, items: (request.words as { item: string }[]).map(({ item: itemId }) => ({ state: 'available',
                summary: { itemId, title: itemId, sound: null, reading: null, meaning: ['Fixture meaning'], presentation: null } })) });
            case 'material_eligibility': return JSON.stringify({ type: 'material_eligibility',
              items: [{ item: { packageId: 'package', itemId: 'tokyo' },
                availability: { state: 'existing', materialId: material.id, excluded: false }, externalStorage: [] }] });
            case 'materials': return JSON.stringify({ type: 'materials', page: { items: [material], next: null } });
            case 'material': return JSON.stringify({ type: 'material', material });
            case 'review_sessions': return JSON.stringify({ type: 'review_sessions', sessions: [review] });
            case 'review_session': return JSON.stringify({ type: 'review_session', session: review });
            case 'review': {
              const command = request.command;
              if (!review.encounter || !object(command) || command.kind !== 'scaffold' || command.scaffold !== 'source'
                || command.encounterId !== review.encounter.id || !object(command.mutation)
                || command.mutation.sessionId !== review.id || command.mutation.expectedRevision !== review.revision)
                throw new Error('Invalid Review source scaffold');
              review.revision++;
              review.encounter.conditions.scaffolds = ['source'];
              return JSON.stringify({ type: 'review', commit: {
                commandId: command.mutation.commandId, committedRevision: review.revision, session: review,
              } });
            }
            case 'return_review_source':
              if (!review.encounter || request.sessionId !== review.id || request.encounterId !== review.encounter.id
                || !review.encounter.conditions.scaffolds.includes('source'))
                throw new Error('Review source return must use the admitted encounter and the recorded scaffold');
              state.source.position = { parserRevision: 'parser-1', resource: 'chapter', blockId: 'seed', offset: 5 };
              return JSON.stringify({ type: 'document_material_source', window: windowAt(state.source.position),
                anchor: review.encounter.source });
            case 'return_material_source':
              if (!material.content.source) return JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } });
              state.source.position = { parserRevision: 'parser-1', resource: 'chapter', blockId: 'seed', offset: 5 };
              return JSON.stringify({ type: 'document_material_source', window: windowAt(state.source.position), anchor });
            default: throw new Error(`Unimplemented fixture request: ${request.type}`);
          }
        },
      },
    });
  }, { source, batch, material, anchor, theme: initialTheme, reviewReturn, analysisFails });
  if (reviewReturn) {
    await page.goto('/review?sessionId=book-review');
    await expect(page.getByTestId('review-cue')).toContainText('東京');
    return;
  }
  await page.goto('/reader?id=reader-source');
  await expect(page.getByTestId('reader-title')).toHaveText(source.source.title);
  if (analysisFails) return;
  const token = canvas(page).getByRole('button', { name: '東京: untracked', exact: true });
  await expect(token).toBeVisible();
}

for (const width of [1280, 390]) {
test(`a failed lookup stays one line of the status strip and the Vocabulary panel names it at ${width}px @reader`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await start(page, false, true);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Words on this page couldn’t be looked up.');
  const strip = (await page.getByTestId('reader-status').boundingBox())!;
  const box = (await notice.boundingBox())!;
  expect(box.y).toBeGreaterThanOrEqual(strip.y - 1);
  expect(box.y + box.height).toBeLessThanOrEqual(strip.y + strip.height + 1);
  expect(box.x + box.width).toBeLessThanOrEqual(strip.x + strip.width + 1);
  // The strip does not grow over the page: the canvas ends where the strip begins.
  const area = (await page.getByTestId('reader-canvas').boundingBox())!;
  expect(area.y + area.height).toBeLessThanOrEqual(strip.y + 1);
  await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
  await expect(page.getByTestId('reader-side-panel').getByText('Words on this page couldn’t be looked up.', { exact: true })).toBeVisible();
  await expect(page.getByTestId('reader-side-panel').getByText('No words here yet.', { exact: true })).toHaveCount(0);
  await expect(notice.getByRole('button', { name: 'Retry', exact: true })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath(`reader-lookup-failed-${width}.png`) });
});
}

test('the narrow Reader toolbar is one row with the full title and every control reachable @reader', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await start(page);
  const toolbar = (await page.getByTestId('reader-toolbar').boundingBox())!;
  for (const name of ['Home', 'Show vocabulary', 'More reader controls']) {
    const control = (await page.getByTestId('reader-toolbar').getByRole('button', { name, exact: true }).boundingBox())!;
    expect(control.x + control.width, name).toBeLessThanOrEqual(toolbar.x + toolbar.width + 1);
    // One row: no control sits below another.
    expect(control.height, name).toBeGreaterThan(toolbar.height / 2);
  }
  // The title keeps the row's free width: it is shown whole, not cut to an ellipsis.
  const title = page.getByTestId('reader-title');
  expect(await title.evaluate(node => node.scrollWidth <= node.clientWidth)).toBe(true);
  // Page turns sit beside the position in the status strip, inside the window.
  const strip = (await page.getByTestId('reader-status').boundingBox())!;
  for (const name of ['Previous passage', 'Next passage']) {
    const control = (await page.getByTestId('reader-status').getByRole('button', { name, exact: true }).boundingBox())!;
    expect(control.x + control.width, name).toBeLessThanOrEqual(strip.x + strip.width + 1);
  }
  await page.getByTestId('reader-toolbar').getByRole('button', { name: 'More reader controls', exact: true }).click();
  await expect(page.getByRole('menuitem', { name: 'Page rail' })).toBeVisible();
  await page.getByRole('menuitem', { name: 'View options' }).click();
  await expect(page.getByTestId('reader-options-panel')).toBeVisible();
});

test('mixed writing modes do not overlap and next navigates within the loaded source window @reader', async ({ page }) => {
  await start(page);
  const rectangles = await page.getByRole('document', { name: 'Document text' }).evaluate(node =>
    [...node.children].map(child => {
      const box = child.getBoundingClientRect();
      return { left: box.left, right: box.right, top: box.top, bottom: box.bottom };
    }));
  for (let index = 1; index < rectangles.length; index++) {
    const before = rectangles[index - 1], after = rectangles[index];
    expect(before.right <= after.left || after.right <= before.left
      || before.bottom <= after.top || after.bottom <= before.top).toBe(true);
  }
  await expect(page.getByRole('button', { name: 'Next passage', exact: true })).toBeEnabled();

  await page.getByRole('button', { name: 'Next passage', exact: true }).click();

  await expect(page.getByTestId('reader-position')).toHaveText('2/4');
  const requests = await page.evaluate(() => window.__readerRequests);
  expect(requests.some(request => request.type === 'document_window'
    && request.position?.blockId === position('seed').blockId)).toBe(true);
  await expect(page.getByRole('button', { name: 'Previous passage', exact: true })).toBeEnabled();
});

test('a pageless source counts passages, shows no page layout and names its controls on hover @reader', async ({ page }) => {
  // The toolbar repeats the position only when it has room beside the page layout controls.
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page);
  await expect(page.getByTestId('reader-toolbar-position')).toHaveText('1/4');
  await expect(page.getByTestId('reader-page-rail').getByText('1', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: 'Next passage', exact: true }).hover();
  await expect(page.getByTestId('tooltip')).toHaveText('Next passage');
  await page.getByTestId('reader-canvas').hover();
  await expect(page.getByTestId('tooltip')).toHaveCount(0);
  await expect(page.getByRole('combobox', { name: 'Page layout' })).toHaveCount(0);
});

test('opening a captured document Material dismisses Inspector before exposing its editor @reader @inspector @material', async ({ page }) => {
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  await openSaved(page.getByTestId('inspector-panel'));

  await expect(page.getByTestId('material-phrase')).toHaveValue('東京');
  await expect(page.getByTestId('inspector-panel')).toHaveCount(0);
  await expect(page.getByRole('document', { name: 'Document text' })).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Return to source', exact: true })).toBeVisible();
});

test('the narrow Inspector tray never covers the inspected word @reader @inspector', async ({ page }) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const word = canvas(page).getByRole('button', { name: '東京: untracked', exact: true, includeHidden: true });
  const panel = page.getByTestId('inspector-panel');
  await expect(panel).toBeVisible();
  await expect.poll(async () => {
    const [wordBox, panelBox] = await Promise.all([word.boundingBox(), panel.boundingBox()]);
    return !!wordBox && !!panelBox && (wordBox.y + wordBox.height <= panelBox.y || panelBox.y + panelBox.height <= wordBox.y);
  }).toBe(true);
});

test('Review Return preserves its admitted passage after the Material source is cleared @reader @review @material', async ({ page }, testInfo) => {
  await start(page, true);

  await page.getByRole('button', { name: 'Return to source', exact: true }).click();

  await expect(page.getByTestId('reader-title')).toHaveText(source.source.title);
  await expect(page.getByTestId('reader-position')).toHaveText('2/4');
  const selected = page.getByRole('document', { name: 'Document text' })
    .locator('[data-source-start="5"][data-source-end="11"]');
  await expect(selected).toHaveText('東京');
  await expect(selected).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await page.screenshot({ path: testInfo.outputPath('review-original-document-return.png') });
});

test('source image navigation exposes a real bounded thumbnail without changing the image aspect ratio @reader', async ({ page }, testInfo) => {
  await start(page);
  const preview = page.getByRole('button', { name: 'Read Blue bridge', exact: true });
  await preview.click();
  await expect.soft(preview).toHaveAttribute('aria-pressed', 'true');
  const images = page.getByRole('img', { name: 'Blue bridge', exact: true });
  await expect(images).toHaveCount(2);
  const sizes = await images.evaluateAll(nodes => nodes.map(node => {
    if (!(node instanceof HTMLImageElement)) throw new Error('Expected rendered source and thumbnail images');
    return { width: node.naturalWidth, height: node.naturalHeight, source: node.src };
  }));
  expect(sizes.some(size => size.source.startsWith('data:image/png;') && size.width <= 128
    && size.height <= 160 && size.width / size.height === 2)).toBe(true);
  await expect.poll(() => images.evaluateAll(nodes => nodes
    .filter(node => node.getAttribute('src')?.startsWith('data:image/png;'))
    .map(node => {
      const bounds = node.getBoundingClientRect();
      return bounds.width / bounds.height;
    }))).toEqual([2]);
  await expect(page.getByTestId('reader-position')).toHaveText('4/4');
  await page.screenshot({ path: testInfo.outputPath('reader-source-preview.png') });
});

test('narrow Reader reflows without losing the original source location or hiding navigation @reader @settings', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await start(page);
  await page.getByRole('button', { name: 'Next passage', exact: true }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('2/4');
  const more = page.getByRole('button', { name: 'More reader controls', exact: true });
  await more.click();
  await page.getByRole('menuitem', { name: 'Horizontal text' }).click();
  await expect(page.getByRole('document', { name: 'Document text' }).locator('section').first()).toHaveCSS('writing-mode', 'horizontal-tb');
  await more.click();
  await page.getByRole('menuitem', { name: 'Themes & Settings' }).click();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.screenshot({ path: testInfo.outputPath('reader-appearance-narrow.png') });
  await page.getByRole('button', { name: 'Larger text', exact: true }).click();
  await page.getByRole('button', { name: 'Close Themes & Settings', exact: true }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('2/4');
  await expect(page.getByTestId('reader-title')).toBeInViewport();
  await expect(page.getByTestId('reader-title')).toHaveText('Mixed source.epub');
  const document = page.getByRole('document', { name: 'Document text' });
  await expect(document.locator('section').first()).toHaveCSS('writing-mode', 'horizontal-tb');
  await expect(document.locator('section').first()).toHaveCSS('font-size', '26px');
  const controls = [page.getByRole('button', { name: 'Home', exact: true }),
    page.getByRole('button', { name: 'Next passage', exact: true }), more, document];
  for (const control of controls) {
    const box = await control.boundingBox();
    expect(box).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(0);
    expect(box!.x + box!.width).toBeLessThanOrEqual(393);
    expect(box!.height).toBeGreaterThan(0);
    if (control !== document) expect(box!.height).toBeGreaterThanOrEqual(44);
  }
  await page.screenshot({ path: testInfo.outputPath('reader-narrow.png') });
});
