/// <reference types="node" />
import { test, expect, type Page, type Locator } from '@playwright/test';
import AxeBuilder from '@axe-core/playwright';
import { chooseMoreAction } from './inspector-knowledge';
import { openReaderControl } from './reader-controls';
import type { DocumentWindow, ImageReaderSettings, OcrCorrection, OcrEvidence, OcrPage, OcrProvider, OcrRecovery, OcrRegion, OcrRequest, SourceAnchor } from '@mlearn/contracts';
import { builtInThemes, initialTheme, resolveTheme } from '../../packages/theme/src/theme';

const canvas = (page: Page) => page.getByTestId(/^reader-(image|document)-/);

declare global { interface Window {
  __imageReaderRequests: Record<string, unknown>[];
  __imageOcrControl: { hold: boolean; fail: 'cancelled' | 'committed' | null;
    entered: Promise<void>; finished: Promise<void>; release?: () => void };
  __imageImportControl: { hold: boolean; entered: Promise<void>; release?: () => void };
  __imageEligibilityControl: { hold: boolean; entered: Promise<void>; release?: () => void };
  __imageUriControl: { available: boolean };
  /** What arrives broken: a picture that is none, no picture at all, no answer to a word lookup, or none about recognition. */
  __imageFaults?: { picture?: string; undelivered?: string; lookup?: boolean; longText?: boolean; providers?: boolean };
  __imageUnsaved?: string[];
  __imageProviders?: OcrProvider[];
  /** Pages per bounded source window, starting at the reading anchor; the collection always has three. */
  __imageWindowSize?: number;
  /** This page is itself a wide picture instead of an upright page. */
  __imageWidePage?: number;
  __imageOcrInitial?: { hold?: boolean; yields?: boolean; fail?: 'cancelled' | 'committed' };
} }

// These are real exported controls/pixels/geometry with substituted native IPC.
// Recognition quality and persistence are verified separately through real hosts.
async function openVocabulary(page: Page) {
  await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
  const panel = page.getByTestId('reader-side-panel');
  await expect(panel).toBeVisible();
  return panel;
}

async function readerOptions(page: Page) {
  const panel = page.getByTestId('reader-options-panel');
  if (await panel.isVisible()) return panel;
  await openReaderControl(page, 'View options');
  await expect(panel).toBeVisible();
  return panel;
}

async function pageTools(page: Page) {
  const tools = page.getByTestId('reader-page-tools');
  if (!await tools.isVisible()) await openReaderControl(page, 'View options');
  await expect(tools).toBeVisible();
  return tools;
}

async function start(page: Page, home = false, orientation: 'topToBottom' | 'vertical-rl' | null = null, pdf = false, withSenses: boolean | 'one' = false, theme = initialTheme, status = 'untracked', recognized = true) {
  await page.addInitScript(({ theme, orientation, pdf, withSenses, status }) => {
    const collection: DocumentWindow['blocks'] = Array.from({ length: 3 }, (_, index) => ({ resource: `image-${index}`, id: `page-${index}`, kind: pdf ? 'p' : 'image',
      text: pdf ? ['東京', '大阪', '京都'][index] : '', readings: [],
      // The text of a PDF page is no picture; its picture is asked for by page.
      image: pdf ? null : { resourceId: `image-${index}`, alt: `Original ${index + 1}` }, page: index, writingMode: null }));
    const source: DocumentWindow = {
      source: { id: 'scan-book', title: 'Original image collection', documentPath: '/owned/collection.images',
        format: pdf ? 'pdf' : 'images', contentRevision: 'original-pixels', parserRevision: 'images-1', packageId: 'package', packageVersion: '1',
        position: { parserRevision: 'images-1', resource: 'image-0', blockId: 'page-0', offset: 0 },
        appearance: { writingMode: 'auto', font: 'source', fontSize: 24, lineHeight: 1.6, letterSpacing: 0 },
        totalBlocks: 3, totalPages: 3, progression: null, fidelity: [] },
      firstOrdinal: 0,
      blocks: collection.slice(0, window.__imageWindowSize ?? collection.length),
      previous: null, next: null,
    };
    const provider: OcrProvider = { id: 'fixture-sdk', label: 'Fixture on-device provider', revision: '1',
      availability: 'ready', languages: ['ja-JP'], scripts: ['Jpan'] };
    let settings: ImageReaderSettings = { paged: false, fit: 'height', paired: false, firstPageSingle: false, collate: true,
      direction: 'ltr', showOverlay: true, showAnnotations: true };
    // Kept across a reload, as the runtime keeps it across a restart.
    const viewPreferences = () => ({ revision: 0, inlineLevelScale: null, inlineLevelScaleChosen: false, starCollapse: 'auto',
      learningLanguage: 'package', interfaceLanguage: null, pageRail: sessionStorage.getItem('fixture.pageRail') !== 'false',
      marks: [{ environment: 'reader', level: false, reading: true, choices: ['level', 'reading'] }] });
    const originals = new Map<string, string>();
    const recognized = new Map<string, OcrPage>();
    const evidence = new Map<string, OcrEvidence>();
    const correctionReceipts = new Map<string, OcrPage>();
    let loseCorrectionReceipt = true;
    const texts = [orientation ? '日本語を読む' : '東京', '大阪', '京都'];
    texts.forEach((text, index) => {
      const pageWidth = window.__imageWidePage === index ? 1800 : 800;
      const canvas = document.createElement('canvas');
      canvas.width = pageWidth; canvas.height = 1200;
      const context = canvas.getContext('2d');
      if (!context) throw new Error('A real raster fixture requires Canvas2D');
      context.fillStyle = '#fff'; context.fillRect(0, 0, pageWidth, 1200);
      context.fillStyle = '#111'; context.font = '96px sans-serif';
      const vertical = index === 0 && orientation !== null;
      if (vertical) Array.from(text).forEach((glyph, index) => context.fillText(glyph, 100, 200 + index * 100));
      else context.fillText(text, 100, 250);
      const measured = context.measureText(vertical ? '語' : text);
      const x = (100 - measured.actualBoundingBoxLeft) / pageWidth, right = (100 + measured.actualBoundingBoxRight) / pageWidth;
      const y = ((vertical ? 200 : 250) - measured.actualBoundingBoxAscent) / 1200;
      const bottom = ((vertical ? 200 + (Array.from(text).length - 1) * 100 : 250) + measured.actualBoundingBoxDescent) / 1200;
      const resourceId = `image-${index}`;
      let reading: OcrRegion | null = null;
      if (index === 0 && !vertical) {
        context.font = '28px sans-serif'; context.fillText('とうきょう', 100, 140);
        const annotation = context.measureText('とうきょう');
        const left = (100 - annotation.actualBoundingBoxLeft) / pageWidth, right = (100 + annotation.actualBoundingBoxRight) / pageWidth;
        const top = (140 - annotation.actualBoundingBoxAscent) / 1200, bottom = (140 + annotation.actualBoundingBoxDescent) / 1200;
        reading = { id: 'reading-0', text: 'とうきょう', quad: {
          topLeft: { x: left, y: top }, topRight: { x: right, y: top }, bottomRight: { x: right, y: bottom },
          bottomLeft: { x: left, y: bottom } }, candidates: [{ text: 'とうきょう', confidence: 0.9 }],
          language: 'ja-JP', orientation: 'horizontal', readingOf: 'line-0' };
      }
      originals.set(resourceId, canvas.toDataURL('image/png'));
      recognized.set(resourceId, { sourceId: source.source.id, contentRevision: source.source.contentRevision,
        resourceId, ocrRevision: 1, provider, width: pageWidth, height: 1200, crop: null,
        regions: [{ id: `line-${index}`, text: window.__imageFaults?.longText ? text.repeat(700) : text, quad: { topLeft: { x, y }, topRight: { x: right, y },
          bottomRight: { x: right, y: bottom }, bottomLeft: { x, y: bottom } },
          candidates: [{ text, confidence: 0.9 }], language: 'ja-JP', orientation: vertical ? orientation : 'horizontal', readingOf: null },
        ...(reading ? [reading] : [])] });
    });
    for (const original of recognized.values()) evidence.set(`${original.resourceId}:1`, {
      sourceId: original.sourceId, resourceId: original.resourceId, ocrRevision: 1, parentRevision: null,
      request: null, correction: null, package: null, result: {
        requestId: crypto.randomUUID(), provider, width: original.width, height: original.height,
        crop: null, regions: structuredClone(original.regions),
      },
    });
    const requests: Record<string, unknown>[] = [];
    let practiceSession: Record<string, unknown> | null = null;
    let practiceReceipt: unknown = null;
    let losePracticeReceipt = true;
    const reservations = new Set<string>(), cancellations = new Set<string>();
    const actionReceipts = new Map<string, { request: OcrRequest; recovery: OcrRecovery }>();
    let markEntered: () => void = () => {}, markFinished: () => void = () => {};
    const ocrControl: Window['__imageOcrControl'] = { hold: window.__imageOcrInitial?.hold ?? false,
      fail: window.__imageOcrInitial?.fail ?? null,
      entered: new Promise<void>(resolve => { markEntered = resolve; }),
      finished: new Promise<void>(resolve => { markFinished = resolve; }) };
    let markPicker: () => void = () => {};
    const importControl: Window['__imageImportControl'] = { hold: false,
      entered: new Promise<void>(resolve => { markPicker = resolve; }) };
    let markEligibility: () => void = () => {};
    const eligibilityControl: Window['__imageEligibilityControl'] = { hold: false,
      entered: new Promise<void>(resolve => { markEligibility = resolve; }) };
    const imageUriControl = { available: true };
    const unsaved = new Set(window.__imageUnsaved ?? []);
    let nextRead = 0;
    const boundedReads = new Map<string, { completion: Promise<void> | null; cancelled: boolean }>();
    const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
    Object.assign(window, {
      isTauri: true, __MLEARN_MEDIA_BASE__: 'http://127.0.0.1/fixture-media/', __imageReaderRequests: requests,
      __imageOcrControl: ocrControl,
      __imageImportControl: importControl,
      __imageEligibilityControl: eligibilityControl,
      __imageUriControl: imageUriControl,
      __TAURI_INTERNALS__: {
        metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
        transformCallback: () => 1, unregisterCallback: () => {},
        invoke: async function invoke(command: string, args: Record<string, unknown>): Promise<unknown> {
          if (command === 'plugin:event|listen') return 1;
          if (command === 'window_material_active') return false;
          if (command === 'cancel_source_open') return;
          if (command === 'begin_bounded_read') {
            if (boundedReads.size >= 2) throw { type: 'error', failure: { kind: 'busy' } };
            const id = `fixture-read-${++nextRead}`;
            boundedReads.set(id, { completion: null, cancelled: false });
            return id;
          }
          if (command === 'cancel_bounded_read') {
            const id = String(args.id), ticket = boundedReads.get(id);
            if (!ticket) return;
            ticket.cancelled = true;
            if (ticket.completion) await ticket.completion;
            else boundedReads.delete(id);
            return;
          }
          if (command === 'execute_bounded_read') {
            const id = String(args.id), ticket = boundedReads.get(id);
            if (!ticket || ticket.completion) throw { type: 'error', failure: { kind: 'bug', number: 7 } };
            if (!['search_document', 'prepare_source_practice'].includes(JSON.parse(String(args.request)).type)) {
              boundedReads.delete(id);
              throw new Error('This image fixture supports search and source Practice preparation');
            }
            const execution = invoke('runtime_execute', args);
            ticket.completion = execution.then(() => {}, () => {});
            try {
              const value = await execution;
              if (ticket.cancelled) throw { type: 'error', failure: { kind: 'cancelled' } };
              return value;
            } finally { boundedReads.delete(id); }
          }
          if (command === 'copy_text') {
            if (Reflect.get(window, '__copyFails')) throw new Error('Fixture clipboard refused');
            requests.push({ type: command, text: args.text });
            return;
          }
          if (command === 'ocr_providers') {
            if (window.__imageFaults?.providers) throw new Error('Language execution is busy');
            return JSON.stringify(window.__imageProviders ?? [provider]);
          }
          if (command === 'pick_images') {
            requests.push({ type: command, folder: args.folder }); markPicker();
            if (importControl.hold) await new Promise<void>(resolve => { importControl.release = resolve; });
            return { paths: ['/fixture/one.png', '/fixture/two.png', '/fixture/three.png'], title: 'Original image collection' };
          }
          if (command === 'reserve_ocr') {
            const id = String(args.jobId);
            if (reservations.size) throw new Error('Native recognition is already admitted');
            reservations.add(id); requests.push({ type: command, jobId: id }); return;
          }
          if (command === 'cancel_ocr') {
            cancellations.add(String(args.jobId)); requests.push({ type: command, jobId: args.jobId });
            if (window.__imageOcrInitial?.yields) ocrControl.release?.();
            return;
          }
          if (command === 'recognize_image') {
            const request: OcrRequest = JSON.parse(JSON.stringify(args.request));
            if (!reservations.has(request.requestId)) throw new Error('Missing native recognition admission');
            requests.push({ type: command, jobId: args.jobId, request }); markEntered();
            try {
              if (actionReceipts.has(request.requestId)) throw new Error('Terminal OCR requests require native recovery, not another inference');
              actionReceipts.set(request.requestId, { request, recovery: { state: 'pending' } });
              if (ocrControl.hold) await new Promise<void>(resolve => { ocrControl.release = resolve; });
              if (cancellations.has(request.requestId) || ocrControl.fail === 'cancelled') {
                ocrControl.fail = null;
                actionReceipts.set(request.requestId, { request, recovery: { state: 'cancelled' } });
                throw new Error('Native recognition failed and cancelled before publication');
              }
              const original = recognized.get(request.resourceId);
              if (!original) throw new Error('Missing native original');
              const regions = structuredClone(original.regions);
              if (request.crop) {
                const { x, y, width, height } = request.crop;
                regions.push({ id: 'crop-line', text: '区域', quad: {
                  topLeft: { x, y }, topRight: { x: x + width, y }, bottomRight: { x: x + width, y: y + height },
                  bottomLeft: { x, y: y + height } }, candidates: [{ text: '区域', confidence: 0.8 }],
                  language: 'ja-JP', orientation: 'horizontal', readingOf: null });
              }
              const result = { ...original, ocrRevision: original.ocrRevision + 1, crop: request.crop, regions };
              recognized.set(request.resourceId, result); unsaved.delete(request.resourceId);
              actionReceipts.set(request.requestId, { request, recovery: { state: 'completed', page: result } });
              if (ocrControl.fail === 'committed') {
                ocrControl.fail = null;
                throw new Error('Native recognition completion receipt lost');
              }
              return JSON.stringify({ type: 'ocr_page', page: result });
            } finally { reservations.delete(request.requestId); markFinished(); }
          }
          if (command === 'image_page_uri') {
            requests.push({ type: command, resourceId: args.resourceId, crop: args.crop ?? null });
            if (!imageUriControl.available) throw new Error('fixture-original-unavailable');
            if (window.__imageFaults?.undelivered === args.resourceId) throw new Error('fixture-original-unavailable');
            if (window.__imageFaults?.picture === args.resourceId) return 'data:image/png;base64,AAAA';
            const uri = originals.get(String(args.resourceId));
            if (!uri) throw new Error('Unknown original image');
            if (object(args.crop)) {
              const crop = args.crop;
              if (![crop.x, crop.y, crop.width, crop.height].every(value => typeof value === 'number' && Number.isFinite(value)))
                throw new Error('Malformed original-pixel crop');
              const original = new Image(); original.src = uri; await original.decode();
              const canvas = document.createElement('canvas');
              canvas.width = Math.max(1, Math.ceil(Number(crop.width) * original.naturalWidth));
              canvas.height = Math.max(1, Math.ceil(Number(crop.height) * original.naturalHeight));
              const context = canvas.getContext('2d');
              if (!context) throw new Error('Original-pixel crop unavailable');
              context.drawImage(original, Number(crop.x) * original.naturalWidth, Number(crop.y) * original.naturalHeight,
                Number(crop.width) * original.naturalWidth, Number(crop.height) * original.naturalHeight,
                0, 0, canvas.width, canvas.height);
              return canvas.toDataURL('image/png');
            }
            return uri;
          }
          if (command !== 'runtime_execute') throw new Error(`Unexpected native action: ${command}`);
          const request: unknown = JSON.parse(String(args.request));
          if (!object(request) || typeof request.type !== 'string') throw new Error('Invalid fixture action');
          requests.push(request);
          switch (request.type) {
            case 'conversation':
              // No text provider is set up in this fixture.
              if (!object(request.command) || request.command.action !== 'read_provider_settings') throw new Error('Unexpected conversation fixture command');
              return JSON.stringify({ type: 'conversation', result: { kind: 'provider_settings',
                settings: { revision: 0, endpoint: '', model: '', sessionCredentialReady: false } } });
            case 'snapshot': return JSON.stringify({ type: 'snapshot', snapshot: { protocolVersion: 1, revision: 1, theme,
              installedPackages: [{ id: 'package', version: '1', displayName: 'Fixture language', capabilities: ['describe', 'links', 'read', 'ask', 'check'] }],
              codePolicy: 'desktop', catalogConfigured: true, viewPreferences: viewPreferences() } });
            case 'show_page_rail':
              sessionStorage.setItem('fixture.pageRail', String(request.shown));
              return JSON.stringify({ type: 'view_preferences', preferences: viewPreferences() });
            case 'recent_sources': return JSON.stringify({ type: 'sources', sources: [] });
            case 'recent_documents': return JSON.stringify({ type: 'documents', sources: [source.source] });
            case 'what_is': return JSON.stringify({ type: 'file_kind', kind: 'images' });
            case 'import_image_collection': return JSON.stringify({ type: 'document', window: source });
            case 'resume_document': return JSON.stringify({ type: 'document', window: source });
            case 'search_document': {
              if (!object(request.query) || request.query.scope !== 'recognized_pages' || request.query.text !== '大阪'
                || request.query.after !== null) throw new Error('Unexpected saved-recognition search fixture query');
              const original = recognized.get('image-1');
              if (!original) throw new Error('Missing saved page');
              return JSON.stringify({ type: 'document_search', page: {
                sourceId: source.source.id, contentRevision: source.source.contentRevision,
                parserRevision: source.source.parserRevision, scope: 'recognized_pages', text: '大阪',
                scanned: 3, total: 3, unavailable: 0, next: null,
                hits: [{ position: { parserRevision: 'images-1', resource: 'image-1', blockId: 'page-1', offset: 0 },
                  anchor: { sourceId: source.source.id, contentRevision: source.source.contentRevision,
                    packageId: 'package', packageVersion: '1', text: '大阪',
                    locator: { kind: 'image', resourceId: 'image-1', pageIndex: 1, ocrRevision: original.ocrRevision,
                      regionId: 'line-1', contextStart: 0, selectionStart: 0, selectionEnd: 6 } } }],
              } });
            }
            case 'return_source_anchor': {
              const anchor: SourceAnchor = JSON.parse(String(args.request)).anchor;
              if (anchor.locator.kind !== 'image' || anchor.locator.resourceId !== 'image-1'
                || anchor.text !== '大阪' || anchor.locator.selectionStart !== 0 || anchor.locator.selectionEnd !== 6)
                throw new Error('Unexpected original search span');
              const original = recognized.get(anchor.locator.resourceId);
              if (!original || original.ocrRevision !== anchor.locator.ocrRevision) throw new Error('Missing immutable searched page');
              source.source.position = { parserRevision: 'images-1', resource: 'image-1', blockId: 'page-1', offset: 0 };
              return JSON.stringify({ type: 'image_material_source', anchor, page: original,
                window: { ...source, firstOrdinal: 1, blocks: source.blocks.slice(1) } });
            }
            case 'analyze_document': {
              return JSON.stringify({ type: 'document_analysis', batch: {
              sourceId: source.source.id, contentRevision: source.source.contentRevision,
              parserRevision: source.source.parserRevision, packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64),
              blocks: source.blocks.map(block => ({ resource: block.resource, blockId: block.id, start: 0, text: block.text, tokens: [] })),
              annotations: [],
            } }); }
            case 'document_contents': return JSON.stringify({ type: 'document_contents', page: {
              sourceId: source.source.id, parserRevision: source.source.parserRevision, nextOffset: null,
              items: source.blocks.map(block => ({ name: { kind: 'page', number: Number(block.page) + 1 },
                position: { parserRevision: source.source.parserRevision, resource: block.resource, blockId: block.id, offset: 0 } })),
            } });
            case 'document_window': {
              const position = request.position;
              const index = object(position) ? collection.findIndex(block =>
                block.resource === position.resource && block.id === position.blockId) : 0;
              if (index < 0) throw new Error('Requested source window is unavailable');
              return JSON.stringify({ type: 'document', window: { ...source, firstOrdinal: index,
                blocks: collection.slice(index, index + (window.__imageWindowSize ?? collection.length)) } });
            }
            case 'checkpoint_document':
              if (!object(request.checkpoint) || !object(request.checkpoint.position)) throw new Error('Missing original position');
              Object.assign(source.source, { position: request.checkpoint.position });
              return JSON.stringify({ type: 'document', window: source });
            case 'image_reader_settings': return JSON.stringify({ type: 'image_reader_settings', sourceId: source.source.id, settings });
            case 'save_image_reader_settings':
              if (!object(request.settings)) throw new Error('Missing accepted image settings');
              Object.assign(settings, request.settings);
              return JSON.stringify({ type: 'image_reader_settings', sourceId: source.source.id, settings });
            case 'image_page': {
              const index = Number(request.pageIndex);
              if (!Number.isInteger(index) || index < 0 || index >= 3) throw new Error('No such original page');
              return JSON.stringify({ type: 'image_page', page: { sourceId: source.source.id, contentRevision: source.source.contentRevision,
                pageIndex: index, resourceId: `image-${index}`, position: {
                  parserRevision: 'images-1', resource: `image-${index}`, blockId: `page-${index}`, offset: 0 } } });
            }
            case 'read_ocr': return JSON.stringify({ type: 'ocr_cached', page: unsaved.has(String(request.resourceId)) ? null
              : recognized.get(String(request.resourceId)) ?? null });
            case 'ocr_recovery': {
              const original: OcrRequest = JSON.parse(String(args.request)).request;
              const receipt = actionReceipts.get(original.requestId);
              if (receipt && JSON.stringify(receipt.request) !== JSON.stringify(original)) throw new Error('Changed OCR recovery request');
              return JSON.stringify({ type: 'ocr_recovery', recovery: receipt?.recovery ?? { state: 'unknown' } });
            }
            case 'ocr_evidence': {
              const value = evidence.get(`${request.resourceId}:${request.ocrRevision}`);
              if (!value) throw new Error('Unknown immutable recognition evidence');
              return JSON.stringify({ type: 'ocr_evidence', evidence: value });
            }
            case 'correct_ocr': {
              const correction: OcrCorrection = JSON.parse(String(args.request)).correction;
              let saved = correctionReceipts.get(correction.commandId);
              if (!saved) {
                const original = recognized.get(correction.resourceId);
                if (!original || original.ocrRevision !== correction.expectedRevision) throw new Error('Native correction revision conflict');
                saved = { ...original, ocrRevision: original.ocrRevision + 1,
                  regions: original.regions.map(region => region.id === correction.region.id ? structuredClone(correction.region) : region) };
                recognized.set(saved.resourceId, saved); correctionReceipts.set(correction.commandId, saved);
                evidence.set(`${saved.resourceId}:${saved.ocrRevision}`, { sourceId: saved.sourceId, resourceId: saved.resourceId,
                  ocrRevision: saved.ocrRevision, parentRevision: original.ocrRevision,
                  request: null, result: null, correction, package: null });
              }
              if (loseCorrectionReceipt) {
                loseCorrectionReceipt = false;
                return JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } });
              }
              return JSON.stringify({ type: 'ocr_page', page: saved });
            }
            case 'analyze_ocr': {
              if (window.__imageFaults?.lookup) throw new Error('fixture-lookup-unavailable');
              const original = recognized.get(String(request.resourceId));
              if (!original) throw new Error('Missing immutable recognition');
              const ids = request.regionIds;
              if (!Array.isArray(ids)) throw new Error('Missing bounded original regions');
              const found = (item: string) => ({ item, seen: [], link: `${item}/reading>sound` });
              const selected = original.regions.filter(region => ids.includes(region.id));
              const regions = selected.map(region => ({ regionId: region.id, text: region.text,
                tokens: orientation && region.id === 'line-0' ? [
                  { start: 0, end: 9, text: '日本語', content: { kind: 'word', candidates: [found('first-word')] } },
                  { start: 9, end: 12, text: 'を', content: { kind: 'text' } },
                  { start: 12, end: 18, text: '読む', content: { kind: 'word', candidates: [found('last-word')] } },
                ] : [{ start: 0, end: new TextEncoder().encode(region.text).length, text: region.text, content: { kind: 'word', candidates: [found(region.id)] } }] }));
              return JSON.stringify({ type: 'ocr_analysis', batch: { sourceId: source.source.id, contentRevision: source.source.contentRevision,
                resourceId: original.resourceId, ocrRevision: original.ocrRevision, packageId: 'package', packageVersion: '1',
                packageRevision: 'a'.repeat(64), regions,
                annotations: regions.flatMap(region => region.tokens.filter(token => token.content.kind === 'word')
                  .map(token => ({ regionId: region.regionId, tokenStart: token.start, status }))) } });
            }
            case 'describe_language': return JSON.stringify({ type: 'language', description: {
              language: 'fixture', label: 'Fixture language', attribution: 'Fixture dictionary',
              channels: [{ id: 'text', label: 'Text', unit: 'text' }], situations: [],
              kinds: [{ id: 'spoken', label: 'Reading', ends: [{ end: 'form', label: 'Form' }, { end: 'sound', label: 'Sound' }] }],
              abilities: [{ id: 'reading', label: 'Reading', kind: 'spoken', end: 'sound' }] } });
            case 'look_up': return JSON.stringify({ type: 'item', item: {
              packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64), states: [],
              said: [],
              meant: Array.from({ length: withSenses && withSenses !== 'one' ? 2 : 1 }, () => ({ reading: 'line-0/reading>sound' })),
              sounds: { shown: 'とうきょう', reading: 'とうきょう', spoken: 'とうきょう' },
              item: { item: 'line-0', label: 'noun', shown: [{ ch: 'text', v: '東京' }, { ch: 'sound', v: 'とうきょう' }],
                links: [{ link: 'line-0/reading', kind: 'spoken', ends: {} }], main: { reading: 'line-0/reading>sound' },
                senses: withSenses === 'one' ? [
                  { dot: 'sense:place', heading: 'place', labels: ['place'], texts: ['Tokyo metropolitan area'], examples: [], notes: [], language: 'en', from: null },
                ] : withSenses ? [
                  { dot: 'sense:noun', heading: 'noun', labels: ['noun'], texts: ['Tokyo'], examples: [], notes: [], language: 'en', from: null },
                  { dot: 'sense:place', heading: 'place', labels: ['place'], texts: ['Tokyo metropolitan area'], examples: [], notes: [], language: 'en', from: null },
                ] : [{ dot: 'sense:noun', heading: 'noun', labels: ['noun'], texts: ['Tokyo'], examples: [], notes: [], language: 'en', from: null }], attribution: 'Fixture dictionary' } } });
            case 'item_summaries': return JSON.stringify({ type: 'item_summaries', packageId: request.packageId,
              packageRevision: request.packageRevision, items: (request.words as { item: string }[]).map(({ item: itemId }) => ({ state: 'available',
                summary: { itemId, title: '東京', sound: 'とうきょう', reading: 'とうきょう', meaning: ['Tokyo'], presentation: null } })) });
            case 'capture_materials': {
              if (!object(request.batch) || !Array.isArray(request.batch.commands)) throw new Error('Missing capture batch');
              if (Reflect.get(window, '__captureFails')) throw new Error('Fixture capture destination unavailable');
              return JSON.stringify({ type: 'material_captured', results: request.batch.commands.map(command => {
                if (!object(command) || typeof command.commandId !== 'string') throw new Error('Missing capture command identity');
                return { state: 'saved', commandId: command.commandId, materialId: `material-${'c'.repeat(64)}`, committedRevision: 1, reused: false };
              }) });
            }
            case 'material_eligibility': {
              if (eligibilityControl.hold) {
                markEligibility();
                await new Promise<void>(resolve => { eligibilityControl.release = resolve; });
              }
              return JSON.stringify({ type: 'material_eligibility', items: [{
                item: { packageId: 'package', itemId: 'line-0' }, availability: Reflect.get(window, '__captureEligible') ? { state: 'eligible' }
                  : { state: 'existing', materialId: 'saved-tokyo', excluded: false }, externalStorage: [] }] });
            }
            case 'prepare_source_practice': {
              if (!Array.isArray(request.items)) throw new Error('Missing source Practice targets');
              return JSON.stringify({ type: 'source_practice', items: request.items.map(target => {
                if (!object(target)) throw new Error('Invalid source Practice target');
                return { ...target, packageId: request.packageId, packageRevision: request.packageRevision,
                  abilities: ['package:meaning'] };
              }) });
            }
            case 'review': {
              if (!object(request.command) || request.command.kind !== 'start' || !object(request.command.start))
                throw new Error('Source practice must use the shared native Start command');
              const start = request.command.start;
              if (!object(start.mode) || start.mode.kind !== 'item_practice' || !Array.isArray(start.mode.items)
                || !object(start.mode.items[0])) throw new Error('Missing finite source practice membership');
              if (practiceReceipt !== null && practiceReceipt !== start.commandId) throw new Error('Practice retry changed command identity');
              practiceReceipt = start.commandId;
              practiceSession ??= { id: start.sessionId, revision: 1, mode: start.mode, state: 'active', completed: 0,
                total: 1, canUndo: false, encounter: {
                  id: 'practice-encounter', workId: 'practice-work', itemId: start.mode.items[0].itemId,
                  packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64), questionId: 'written',
                  questionContractVersion: 1, direction: 'written', cue: '東京', answer: null, source: start.mode.items[0].source,
                  requiredMedia: null, givenAway: [], correction: false,
                  parts: [{ id: 'meaning', label: 'Meaning', mnemonic: null,
                    link: `${start.mode.items[0].itemId}/meaning>sense`, ability: 'package:meaning' }],
                  task: { responseSpec: { kind: 'self_report' },
                    attribution: 'Fixture package', limit: 'dictionary_facts' },
                  conditions: { revealed: false, timesShown: 1, scaffolds: ['source'], delivery: 'not_required' },
                } };
              if (losePracticeReceipt) {
                losePracticeReceipt = false;
                return JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } });
              }
              return JSON.stringify({ type: 'review', commit: { commandId: start.commandId, committedRevision: 1, session: practiceSession } });
            }
            case 'review_sessions': return JSON.stringify({ type: 'review_sessions', sessions: practiceSession ? [practiceSession] : [] });
            case 'review_session':
              if (!practiceSession || practiceSession.id !== request.sessionId) throw new Error('Missing admitted practice');
              return JSON.stringify({ type: 'review_session', session: practiceSession });
            case 'materials': return JSON.stringify({ type: 'materials', page: { items: [], next: null } });
            default: throw new Error(`Unexpected image-source operation: ${request.type}`);
          }
        },
      },
    });
  }, { theme, orientation, pdf, withSenses, status });
  await page.goto(home ? '/' : '/reader?id=scan-book');
  if (home) {
    // The Read tile leads to every way into Reader; its Open document action goes straight to the picker.
    await page.getByRole('button', { name: 'Read', exact: true }).press('Enter');
    await expect(page.getByRole('button', { name: 'Open images', exact: true })).toBeEnabled();
    return;
  }
  if (pdf) {
    await readerOptions(page);
    await expect(page.getByRole('button', { name: 'View PDF pages', exact: true })).toBeVisible();
    return;
  }
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  if (recognized) await expect(canvas(page).getByRole('button', { name: `${orientation ? '日本語' : '東京'}: ${status.replace(/^inferred_(.*)$/, '$1?')}`, exact: true })).toBeVisible();
}

for (const width of [1500, 1080, 393]) {
test(`Reader toolbar and status strip keep the golden image controls accessible at ${width}px @reader @settings`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  const toolbar = await page.getByTestId('reader-toolbar').boundingBox();
  if (!toolbar) throw new Error('Reader toolbar geometry is unavailable');
  // Narrow windows keep one toolbar row: the layout choices are in More.
  const layout = width >= 900 ? [page.getByRole('combobox', { name: /^Image fit:/ }), page.getByRole('combobox', { name: /^Page layout:/ }),
    page.getByRole('combobox', { name: /^Page order:/ }), page.getByRole('button', { name: 'First solo: First page alone', exact: true })]
    : [page.getByRole('button', { name: 'More reader controls', exact: true })];
  const turns = [page.getByRole('button', { name: 'Previous page', exact: true }), page.getByRole('button', { name: 'Next page', exact: true })];
  // Narrow windows turn pages beside the position in the status strip, so the title keeps the toolbar's width.
  const controls = [page.getByRole('button', { name: 'Home', exact: true }), ...layout, ...(width >= 900 ? turns : []),
    page.getByRole('button', { name: /^(Show|Hide) vocabulary$/ })];
  if (width < 900) {
    const strip = (await page.getByTestId('reader-status').boundingBox())!;
    for (const turn of turns) {
      const box = (await page.getByTestId('reader-status').locator(turn).boundingBox())!;
      expect(box.x + box.width).toBeLessThanOrEqual(width);
      expect(box.y).toBeGreaterThanOrEqual(strip.y);
      expect(box.height).toBeGreaterThanOrEqual(44);
    }
  }
  const centers = new Set<number>();
  for (const control of controls) {
    const box = await control.boundingBox();
    if (!box) throw new Error('Reader control geometry is unavailable');
    expect(box.y).toBeGreaterThanOrEqual(toolbar.y);
    expect(box.y + box.height).toBeLessThanOrEqual(toolbar.y + toolbar.height);
    if (width >= 900) {
      centers.add(Math.round((box.y + box.height / 2) / 8));
      expect(box.x + box.width).toBeLessThanOrEqual(width);
    } else expect(box.height).toBeGreaterThanOrEqual(44);
  }
  if (width >= 900) expect(centers.size).toBe(1);
  else {
    await page.getByRole('button', { name: 'More reader controls', exact: true }).click();
    for (const name of ['Fit Height', 'Fit Width', 'Single Page', 'Double Page', 'Pages L→R', 'Pages R→L', 'Crop', 'Reading annotations', 'View options'])
      await expect(page.getByRole('menuitem', { name })).toBeVisible();
    await page.keyboard.press('Escape');
  }
  for (const name of ['Previous page', 'Next page', 'Home']) {
    const box = await page.getByRole('button', { name, exact: true }).boundingBox();
    expect(box!.x).toBeGreaterThanOrEqual(0); expect(box!.x + box!.width).toBeLessThanOrEqual(width);
  }
  await expect(page.getByTestId('reader-title')).toBeVisible();
  const footer = page.getByTestId('reader-status');
  // Narrow strips keep the position, page turns and the inspection trigger; annotations are in More.
  await expect(footer.getByRole('button', { name: 'Reading annotations: On', exact: true })).toHaveCount(width >= 900 ? 1 : 0);
  await expect(footer.getByRole('combobox', { name: /^Show tooltip on:/ })).toHaveCount(1);
  // Crop and the magnifier key live where their effect is seen; OCR diagnostics are not chrome.
  await expect(footer.getByRole('button', { name: 'Crop: Off', exact: true })).toHaveCount(width >= 900 ? 1 : 0);
  // The key hint is a caption; narrow strips keep only controls and state.
  await expect(footer.getByText('Press Z to open magnifier', { exact: true })).toHaveCount(width >= 900 ? 1 : 0);
  await expect(footer.getByRole('button', { name: 'OCR reading filter: Off', exact: true })).toHaveCount(0);
  const tools = await pageTools(page);
  for (const name of ['Cover printed readings', 'Magnifier'])
    await expect(tools.getByRole('button', { name, exact: true })).toHaveAttribute('aria-pressed', 'false');
  await page.screenshot({ path: testInfo.outputPath('reader-toolbar.png') });
  const options = await readerOptions(page);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(options.getByRole('combobox', { name: /^Source language:/ })).toBeVisible();
  await options.getByRole('button', { name: 'Search source', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Search source', exact: true })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('reader-image-search.png') });
});
}

test('Reader opens the shared document entry from its source options @reader @home', async ({ page }) => {
  await start(page);
  await (await readerOptions(page)).getByRole('button', { name: 'Open another document', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Open a document', exact: true })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Open images', exact: true })).toBeEnabled();
});

for (const width of [1500, 393]) {
test(`Reader chrome preserves the dark reference looks at ${width}px @reader @settings`, async ({ page }, info) => {
  const dark = builtInThemes.find(theme => theme.id === 'mlearn.dark-quartz');
  if (!dark) throw new Error('Dark Quartz fixture is unavailable');
  await page.setViewportSize({ width, height: 900 });
  await start(page, false, null, false, false, dark);
  await expect(page.getByTestId('reader-title')).toBeInViewport({ ratio: 1 });
  const toolbar = page.getByTestId('reader-toolbar');
  const footer = page.getByTestId('reader-status');
  await expect(page.getByRole('button', { name: width >= 900 ? 'View options' : 'More reader controls', exact: true })).toBeVisible();
  await expect(footer.getByRole('button', { name: /^Debug/ })).toHaveCount(0);
  const title = await toolbar.getByTestId('reader-title').boundingBox();
  const frame = await toolbar.boundingBox();
  if (!title || !frame) throw new Error('Reader chrome geometry is unavailable');
  expect(title.x + title.width).toBeLessThanOrEqual(width);
  expect(frame.height).toBeLessThanOrEqual(width < 700 ? 112 : 52);
  await page.screenshot({ path: info.outputPath(`reader-dark-chrome-${width}.png`) });
});
}

for (const width of [1080, 390]) {
for (const [status, spoken] of [['known', 'known'], ['unknown', 'unknown'], ['inferred_known', 'known?'], ['inferred_unknown', 'unknown?']] as const) {
test(`original image hit areas preserve publisher pixels for ${status} at ${width} @reader`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page, false, null, false, false, initialTheme, status);
  const word = page.locator('[data-ocr-region="line-0"]').getByRole('button');
  await expect(word).toHaveAccessibleName(`東京: ${spoken}`);
  await page.screenshot({ path: testInfo.outputPath('original-image-annotation.png') });
  // Transparent descendants alone do not suppress a button's own underline.
  await expect(word).toHaveCSS('color', 'rgba(0, 0, 0, 0)');
  await word.click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
});
}
}

for (const width of [1080, 390]) {
test(`source image retry recovers original pixels without repeating recognition at ${width} @reader`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await start(page, true);
  await page.evaluate(() => { window.__imageUriControl.available = false; });
  await page.getByRole('button', { name: 'Open images', exact: true }).click();
  await expect(page.getByTestId('reader-status').getByRole('alert')).toHaveText('This page couldn’t be shown.');
  const retry = page.getByTestId('reader-status').getByRole('button', { name: 'Retry', exact: true });
  await expect(retry).toBeVisible();
  await expect(page.getByTestId('reader-image-loading')).not.toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('source-unavailable.png') });
  await page.evaluate(() => { window.__imageUriControl.available = true; });
  await retry.click();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  const requests = await page.evaluate(() => window.__imageReaderRequests);
  expect(requests.filter(request => request.type === 'image_page_uri' && request.resourceId === 'image-0')).toHaveLength(2);
  expect(requests.filter(request => request.type === 'analyze_ocr')).toHaveLength(1);
  expect(requests.filter(request => request.type === 'recognize_image')).toHaveLength(0);
  await page.screenshot({ path: testInfo.outputPath('source-recovered.png') });
});
}

test('original PDF presentation does not analyze hidden document text during source navigation @reader', async ({ page }) => {
  await start(page, false, null, true);
  const asked = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'analyze_document').length);
  // The text of each page in view, once.
  await expect.poll(asked).toBe(3);
  await page.getByRole('button', { name: 'View PDF pages', exact: true }).click();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('2/3');
  expect(await asked()).toBe(3);
  await readerOptions(page);
  await page.getByRole('button', { name: 'Read PDF text', exact: true }).click();
  await expect.poll(asked).toBeGreaterThan(3);
});

for (const width of [1080, 390]) {
for (const orientation of ['topToBottom', 'vertical-rl'] as const) {
test(`vertical source tokens follow their original column for ${orientation} observations at ${width} @reader`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await start(page, false, orientation);
  const first = await canvas(page).getByRole('button', { name: '日本語: untracked', exact: true }).boundingBox();
  const last = await canvas(page).getByRole('button', { name: '読む: untracked', exact: true }).boundingBox();
  const column = await page.locator('[data-ocr-region="line-0"]').boundingBox();
  expect(first).not.toBeNull(); expect(last).not.toBeNull(); expect(column).not.toBeNull();
  expect(first!.height).toBeGreaterThan(column!.height * 0.35);
  expect(last!.y).toBeGreaterThan(column!.y + column!.height * 0.5);
  expect(last!.y).toBeGreaterThanOrEqual(first!.y + first!.height - 1);
  expect(last!.x).toBeLessThan(first!.x + first!.width);
  expect(last!.x + last!.width).toBeGreaterThan(first!.x);
  await page.screenshot({ path: testInfo.outputPath('vertical-source-word-alignment.png') });
});
}
}

for (const folder of [false, true]) {
test(`Home admits an actual selected image ${folder ? 'folder' : 'collection'} through the existing native source owner @home @reader`, async ({ page }, testInfo) => {
  if (!folder) await page.setViewportSize({ width: 390, height: 844 });
  await start(page, true);
  const entry = page.getByRole('button', { name: folder ? 'Open image folder' : 'Open images', exact: true });
  await entry.scrollIntoViewIfNeeded();
  const bounds = await entry.boundingBox();
  expect(bounds).not.toBeNull();
  expect(bounds!.x + bounds!.width).toBeLessThanOrEqual(page.viewportSize()!.width);
  if (folder) expect((await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze()).violations).toEqual([]);
  await page.screenshot({ path: testInfo.outputPath('home-image-entry.png') });
  await entry.click();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  const requests = await page.evaluate(() => window.__imageReaderRequests);
  expect(requests.find(request => request.type === 'pick_images')).toEqual({ type: 'pick_images', folder });
  expect(requests.find(request => request.type === 'import_image_collection')).toMatchObject({
    packageId: 'package', paths: ['/fixture/one.png', '/fixture/two.png', '/fixture/three.png'], title: 'Original image collection',
  });
  await page.screenshot({ path: testInfo.outputPath('home-image-admitted.png') });
});
}

test('source entry requires an explicit replacement for an unavailable language @reader @watch @home @settings', async ({ page }) => {
  await start(page, true);
  for (const [route, action] of [['reader', 'Open document'], ['watch', 'Open local video']]) {
    await page.goto(`/${route}?packageId=unavailable-package`);
    await expect(page.getByRole('alert')).toHaveText('The selected source language is unavailable. Choose an installed package.');
    await expect(page.getByRole('button', { name: action, exact: true })).toBeDisabled();
    await page.getByRole('combobox', { name: /^Source language:/ }).click();
    await page.getByRole('option', { name: 'Fixture language', exact: true }).click();
    await expect(page.getByRole('button', { name: action, exact: true })).toBeEnabled();
    expect((await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze()).violations).toEqual([]);
  }
});

test('cancelled native image selection cannot admit or navigate a late picker result @home @reader', async ({ page }) => {
  await start(page, true);
  await page.evaluate(() => { window.__imageImportControl.hold = true; });
  await page.getByRole('button', { name: 'Open images', exact: true }).click();
  await page.evaluate(() => window.__imageImportControl.entered);
  await page.getByRole('button', { name: 'Cancel image opening', exact: true }).click();
  await page.evaluate(() => {
    if (!window.__imageImportControl.release) throw new Error('Native image selection was not held');
    window.__imageImportControl.release();
  });
  await expect(page.getByRole('button', { name: 'Open images', exact: true })).toBeEnabled();
  expect(await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'import_image_collection'))).toHaveLength(0);
  await expect(page.getByTestId('reader-image-ready')).toHaveCount(0);
});

test('source practice retries one frozen request and opens its actually admitted shared encounter @reader @practice @review', async ({ page }, testInfo) => {
  await start(page);
  const words = await openVocabulary(page);
  for (const width of [1080, 390]) {
    await page.setViewportSize({ width, height: 900 });
    const action = words.getByRole('button', { name: 'Practise', exact: true });
    await expect(action).toBeInViewport({ ratio: 1 });
    await page.screenshot({ path: testInfo.outputPath(`source-word-practice-${width}.png`) });
  }
  await page.setViewportSize({ width: 1080, height: 900 });
  await words.getByRole('button', { name: 'Practise', exact: true }).click();
  await expect(words.getByRole('alert')).toHaveText('Practice couldn’t start.');
  await words.getByRole('button', { name: 'Close vocabulary', exact: true }).click();
  await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
  await expect(words.getByRole('alert')).toHaveText('Practice couldn’t start.');
  await words.getByRole('button', { name: 'Retry practice', exact: true }).click();
  await expect(page).toHaveURL(/\/review\?sessionId=/);
  await expect(page.getByText('Word Practice', { exact: true }).first()).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reveal', exact: true })).toBeVisible();
  const starts = await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'review'));
  expect(starts).toHaveLength(2);
  expect(starts[1]).toEqual(starts[0]);
  expect(starts[0]).toMatchObject({ command: { kind: 'start', start: { mode: { kind: 'item_practice', scaffolds: ['source'], items: [{
    itemId: 'line-0', source: { text: '東京', locator: { kind: 'image', resourceId: 'image-0',
      ocrRevision: 1, regionId: 'line-0', contextStart: 0, selectionStart: 0, selectionEnd: 6 } },
  }] } } } });
  await page.screenshot({ path: testInfo.outputPath('source-word-native-practice-entry.png') });
});

for (const viewport of [{ name: 'desktop', width: 1280, height: 900 }, { name: 'narrow', width: 390, height: 844 }]) {
test(`recognition correction retains uncertain identity, refreshes alignment and exposes original evidence on ${viewport.name} @reader @ocr`, async ({ page }, testInfo) => {
  await page.setViewportSize(viewport);
  await start(page);
  // Narrow windows open View options from More; closing the panel returns focus to that toggle.
  const debug = page.getByRole('button',
    { name: viewport.width >= 900 ? 'View options' : 'More reader controls', exact: true });
  const openSettings = async () => {
    await debug.click();
    if (viewport.width < 900) await page.getByRole('menuitem', { name: 'View options' }).click();
  };
  await openSettings();
  const dialog = page.getByTestId('reader-recognition-panel');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await page.screenshot({ path: testInfo.outputPath('recognition-region-draft.png') });
  await dialog.getByRole('button', { name: 'Correct recognized text', exact: true }).click();
  await dialog.getByRole('textbox', { name: 'Recognized text', exact: true }).fill('東京都');
  await dialog.getByRole('button', { name: 'Adjust area', exact: true }).click();
  await dialog.getByRole('textbox', { name: 'Top left X', exact: true }).fill('15');
  await dialog.getByRole('button', { name: 'Save correction', exact: true }).click();
  await expect(dialog.getByRole('alert')).toHaveText('The correction wasn’t saved.');
  await dialog.getByRole('button', { name: 'Close View options', exact: true }).click();
  await expect(debug).toBeFocused();
  await openSettings();
  await expect(dialog.getByRole('alert')).toHaveText('The correction wasn’t saved.');
  await expect(dialog.getByRole('textbox', { name: 'Recognized text', exact: true })).toHaveValue('東京都');
  await dialog.getByRole('button', { name: 'Retry same correction', exact: true }).click();
  await expect(dialog.getByRole('alert')).toHaveCount(0);
  await dialog.getByRole('textbox', { name: 'Recognized text', exact: true }).fill('Unsaved draft');
  await dialog.getByRole('button', { name: 'Reload saved text', exact: true }).click();
  await expect(dialog.getByRole('textbox', { name: 'Recognized text', exact: true })).toHaveValue('東京都');
  await dialog.getByRole('button', { name: 'Details', exact: true }).click();
  await expect(page.getByTestId('ocr-evidence')).toContainText('"ocrRevision": 2');
  await dialog.getByRole('button', { name: 'Earlier version', exact: true }).click();
  await expect(page.getByTestId('ocr-evidence')).toContainText('"ocrRevision": 1');
  const raw = JSON.parse(await page.getByTestId('ocr-evidence').innerText());
  expect(raw.result.regions[0].text).toBe('東京');
  expect(raw.correction).toBeNull();
  const corrections = await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'correct_ocr'));
  expect(corrections).toHaveLength(2); expect(corrections[1]).toEqual(corrections[0]);
  expect(corrections[0]).toMatchObject({ correction: { expectedRevision: 1,
    region: { text: '東京都', quad: { topLeft: { x: 0.15 } } } } });
  await page.screenshot({ path: testInfo.outputPath('recognition-correction-evidence.png') });
  await dialog.getByRole('button', { name: 'Close View options', exact: true }).click();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await expect(canvas(page).getByRole('button', { name: '東京都: untracked', exact: true })).toBeVisible();
  expect(await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'image_page_uri' && request.crop === null && request.resourceId === 'image-0').length)).toBe(1);
});
}

for (const width of [1080, 393]) {
test(`dragged crop recognizes that original area in place without a dialog at ${width}px @reader @ocr`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  const strip = page.getByTestId('reader-status');
  if (width >= 900) await strip.getByRole('button', { name: 'Crop: Off', exact: true }).click();
  else {
    await page.getByRole('button', { name: 'More reader controls', exact: true }).click();
    await page.getByRole('menuitem', { name: 'Crop' }).click();
  }
  await expect(strip.getByRole('button', { name: 'Crop: On', exact: true })).toBeVisible();
  const image = await page.getByRole('img', { name: 'Page 1', exact: true }).boundingBox();
  if (!image) throw new Error('Original image geometry is unavailable');
  await page.mouse.move(image.x + image.width * 0.6, image.y + image.height * 0.6);
  await page.mouse.down();
  await page.mouse.move(image.x + image.width * 0.8, image.y + image.height * 0.8);
  await page.mouse.up();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(canvas(page).getByRole('button', { name: '区域: untracked', exact: true })).toBeVisible();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  await expect(strip.getByRole('button', { name: 'Crop: On', exact: true })).toHaveCount(0);
  const calls = await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'recognize_image'));
  expect(calls).toHaveLength(1);
  expect(calls[0]).toMatchObject({ request: { sourceId: 'scan-book', resourceId: 'image-0',
    contentRevision: 'original-pixels', providerId: 'fixture-sdk', recognitionLanguages: [] } });
  const crop = (calls[0] as { request: { crop: { x: number; y: number; width: number; height: number } } }).request.crop;
  expect(crop.x).toBeCloseTo(0.6, 1); expect(crop.y).toBeCloseTo(0.6, 1);
  expect(crop.width).toBeCloseTo(0.2, 1); expect(crop.height).toBeCloseTo(0.2, 1);
  expect(await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'image_page_uri'
    && request.crop === null && request.resourceId === 'image-0').length)).toBe(1);
  await page.screenshot({ path: testInfo.outputPath('crop-recognized-in-place.png') });
});
}

for (const entry of ['keyboard', 'rail', 'search'] as const) {
test(`${entry} source navigation cancels running recognition without waiting for SDK completion or publishing its stale result @reader @ocr`, async ({ page }, info) => {
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; });
  await page.addInitScript(() => { window.__imageOcrInitial = { hold: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await expect(page.getByTestId('reader-recognizing')).toBeVisible();
  await page.evaluate(() => window.__imageOcrControl.entered);
  if (entry === 'keyboard') {
    await page.getByRole('document', { name: 'Image pages', exact: true }).focus();
    await page.keyboard.press('PageDown');
  } else if (entry === 'rail') {
    await page.getByRole('button', { name: /^Page 2/ }).click();
  } else {
    await (await readerOptions(page)).getByRole('button', { name: 'Search source', exact: true }).click();
    const search = page.getByRole('dialog', { name: 'Search source', exact: true });
    await search.getByRole('textbox', { name: 'Search this source', exact: true }).fill('大阪');
    await search.getByRole('button', { name: 'Search', exact: true }).click();
    await expect(search.getByRole('button', { name: '大阪', exact: true })).toBeVisible();
    await page.screenshot({ path: info.outputPath('recognized-search-desktop.png') });
    await page.setViewportSize({ width: 390, height: 844 });
    await page.screenshot({ path: info.outputPath('recognized-search-phone.png') });
    await search.getByRole('button', { name: '大阪', exact: true }).click();
  }
  await expect(page.getByTestId('reader-position')).toHaveText('2/3');
  await expect(canvas(page).getByRole('button', { name: '大阪: untracked', exact: true })).toBeVisible();
  const cancelled = await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'cancel_ocr'));
  expect(cancelled).toHaveLength(1);
  await page.evaluate(() => {
    if (!window.__imageOcrControl.release) throw new Error('Native inference was not held');
    window.__imageOcrControl.release();
  });
  await page.evaluate(() => window.__imageOcrControl.finished);
  await expect(page.getByTestId('reader-recognizing')).toHaveCount(0);
  await expect(page.getByTestId('reader-position')).toHaveText('2/3');
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toHaveCount(0);
  if (entry === 'search') {
    const requests = await page.evaluate(() => window.__imageReaderRequests);
    expect(requests.filter(request => request.type === 'recognize_image')).toHaveLength(1);
    expect(requests.filter(request => request.type === 'return_source_anchor')).toHaveLength(1);
    await page.evaluate(() => { window.__imageOcrControl.hold = false; });
    await (await readerOptions(page)).getByRole('button', { name: 'Search source', exact: true }).click();
    await page.getByRole('button', { name: 'Return to reading position', exact: true }).click();
    await expect(page.getByTestId('reader-position')).toHaveText('1/3');
    // Returning to the page whose recognition was cancelled starts it again.
    await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
    expect(await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'recognize_image').length)).toBe(2);
  }
});
}

test('opening an unrecognized page recognizes it in place and a learner stop waits for Retry @reader @ocr', async ({ page }) => {
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageOcrInitial = { hold: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  const working = page.getByTestId('reader-recognizing');
  await expect(working.getByRole('button', { name: 'Recognizing…', exact: true })).toBeVisible();
  await expect((await openVocabulary(page)).getByText('Recognizing…', { exact: true })).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await working.getByRole('button', { name: 'Recognizing…', exact: true }).click();
  await page.evaluate(() => { window.__imageOcrControl.hold = false; window.__imageOcrControl.release?.(); });
  await page.evaluate(() => window.__imageOcrControl.finished);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Text recognition stopped.');
  const recognitions = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'recognize_image').length);
  expect(await recognitions()).toBe(1);
  expect(await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'cancel_ocr').length)).toBe(1);
  await notice.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  expect(await recognitions()).toBe(2);
});

for (const failure of ['cancelled', 'committed'] as const) {
test(`recognition retry resolves native ${failure} state without resurrecting or duplicating inference @reader @ocr`, async ({ page }) => {
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; });
  await page.addInitScript(failure => { window.__imageOcrInitial = { fail: failure }; }, failure);
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Text recognition didn’t finish.');
  await notice.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  const requests = await page.evaluate(() => window.__imageReaderRequests);
  const inference = requests.filter(request => request.type === 'recognize_image');
  expect(inference).toHaveLength(failure === 'cancelled' ? 2 : 1);
  expect(requests.filter(request => request.type === 'ocr_recovery')).toHaveLength(1);
  if (failure === 'cancelled') expect(inference[0]).not.toEqual(inference[1]);
});
}

test('original image targets open shared Inspector and RTL pairing preserves original page membership @reader @inspector', async ({ page }, testInfo) => {
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
  await expect(page.getByTestId('inspector-panel').getByText('Tokyo', { exact: true }).first()).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath('image-reader-desktop-inspector.png') });
  await page.keyboard.press('Escape');
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  await expect(page.getByRole('img', { name: /^Page [12]$/ })).toHaveCount(2);
  await page.getByRole('combobox', { name: /^Page order:/ }).click();
  await page.getByRole('option', { name: 'Pages R→L', exact: true }).click();
  const first = await page.getByRole('img', { name: 'Page 1', exact: true }).boundingBox();
  const second = await page.getByRole('img', { name: 'Page 2', exact: true }).boundingBox();
  expect(first).not.toBeNull(); expect(second).not.toBeNull();
  expect(first!.x).toBeGreaterThan(second!.x);
  await expect(page.getByTestId('reader-position')).toHaveText('1/3');
  await page.screenshot({ path: testInfo.outputPath('image-reader-spread-rtl.png') });
});

const darkQuartz = () => {
  const dark = builtInThemes.find(theme => theme.id === 'mlearn.dark-quartz');
  if (!dark) throw new Error('Dark Quartz fixture is unavailable');
  return dark;
};

test('a Double Page spread at Fit Height fits beside the Vocabulary panel with its pages joined @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page, false, null, false, false, darkQuartz());
  await openVocabulary(page);
  await expect(page.getByRole('combobox', { name: /^Image fit: Fit Height/ })).toBeVisible();
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  await expect(page.getByRole('img', { name: /^Page [12]$/ })).toHaveCount(2);
  const area = (await page.getByTestId('reader-canvas').boundingBox())!;
  const pages = await Promise.all(['Page 1', 'Page 2'].map(name => page.getByRole('img', { name, exact: true }).boundingBox()));
  for (const box of pages) {
    expect(box).not.toBeNull();
    expect(box!.x).toBeGreaterThanOrEqual(area.x - 1);
    expect(box!.x + box!.width).toBeLessThanOrEqual(area.x + area.width + 1);
  }
  // Collated: the two pages meet at the gutter instead of each floating in its own half.
  const [left, right] = pages.sort((a, b) => a!.x - b!.x);
  expect(Math.abs(left!.x + left!.width - right!.x)).toBeLessThanOrEqual(1);
  await page.screenshot({ path: testInfo.outputPath('reader-double-page-dark-1280.png') });
});

test('an odd last page in Double Page stands alone and whole, on a wide and a narrow screen @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page, false, null, false, false, darkQuartz());
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  await expect(page.getByRole('img', { name: /^Page [12]$/ })).toHaveCount(2);
  await page.getByTestId('reader-page-rail').getByRole('button', { name: /^Page 3(,|$)/ }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('3/3');
  const last = page.getByRole('img', { name: 'Page 3', exact: true });
  for (const [width, height] of [[1280, 900], [390, 844]] as const) {
    await page.setViewportSize({ width, height });
    await expect(page.getByRole('img', { name: /^Page \d+$/ })).toHaveCount(1);
    await expect(last).toBeInViewport({ ratio: 1 });
    const area = (await page.getByTestId('reader-canvas').boundingBox())!;
    const box = (await last.boundingBox())!;
    expect(box.x).toBeGreaterThanOrEqual(area.x - 1);
    expect(box.x + box.width).toBeLessThanOrEqual(area.x + area.width + 1);
    expect(box.y).toBeGreaterThanOrEqual(area.y - 1);
    expect(box.y + box.height).toBeLessThanOrEqual(area.y + area.height + 1);
    await page.screenshot({ path: testInfo.outputPath(`reader-odd-last-page-dark-${width}.png`) });
  }
});

test('a page picture that cannot be drawn says so, and Retry reads it again @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page, true, null, false, false, darkQuartz());
  await page.evaluate(() => { window.__imageFaults = { picture: 'image-0' }; });
  await page.getByRole('button', { name: 'Open images', exact: true }).click();
  const failure = page.getByTestId('reader-status-notice');
  await expect(failure.getByRole('alert')).toHaveText('This page couldn’t be shown.');
  await expect(page.getByTestId('reader-page-opening')).toHaveCount(0);
  await page.evaluate(() => { window.__imageFaults = {}; });
  await failure.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  await expect(failure).toHaveCount(0);
});

test('one broken picture of a double page is said without covering the page that can be read @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1000, height: 640 });
  await start(page, false, null, false, false, darkQuartz());
  await page.evaluate(() => { window.__imageFaults = { picture: 'image-1' }; });
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  const said = page.getByRole('alert').filter({ hasText: 'This page couldn’t be shown.' });
  await expect(said).toHaveCount(1);
  const readable = page.getByRole('img', { name: 'Page 1', exact: true });
  for (const [width, height] of [[1000, 640], [1280, 900]] as const) {
    await page.setViewportSize({ width, height });
    await expect.poll(async () => {
      const [text, picture] = [await said.boundingBox(), await readable.boundingBox()];
      return !!text && !!picture && picture.height > 100 && (text.x >= picture.x + picture.width || picture.x >= text.x + text.width
        || text.y >= picture.y + picture.height || picture.y >= text.y + text.height);
    }, { message: `the message beside the readable page at ${width}` }).toBe(true);
    await page.screenshot({ path: testInfo.outputPath(`reader-one-broken-dark-${width}.png`) });
  }
  await page.evaluate(() => { window.__imageFaults = {}; });
  await page.getByRole('button', { name: /^Retry/ }).click();
  await expect(said).toHaveCount(0);
  await expect(page.getByRole('img', { name: /^Page [12]$/ })).toHaveCount(2);
});

test('a double page opens although one of its pictures cannot be delivered, and one Retry brings it @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page, false, null, false, false, darkQuartz());
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  await page.getByRole('button', { name: 'First solo: First page alone', exact: true }).click();
  await expect(page.getByRole('img', { name: /^Page \d$/ })).toHaveCount(1);
  const readable = page.getByRole('img', { name: 'Page 3', exact: true });
  const said = page.getByRole('alert').filter({ hasText: 'This page couldn’t be shown.' });
  for (const way of ['Next page', 'rail'] as const) {
    await page.evaluate(() => { window.__imageFaults = { undelivered: 'image-1' }; });
    if (way === 'rail') await page.getByTestId('reader-page-rail').getByRole('button', { name: /^Page 3(,|$)/ }).click();
    else await page.getByRole('button', { name: way, exact: true }).click();
    await expect(readable).toBeInViewport({ ratio: 1 });
    await expect(said).toHaveCount(1);
    await expect(page.getByRole('alert')).toHaveCount(1);
    await expect(canvas(page).getByRole('button', { name: /^京都: / })).toBeVisible();
    await page.evaluate(() => { window.__imageFaults = {}; });
    await expect(page.getByRole('button', { name: /^Retry/ })).toHaveCount(1);
    await page.getByRole('button', { name: /^Retry/ }).click();
    await expect(said).toHaveCount(0);
    await expect(page.getByRole('img', { name: /^Page [23]$/ })).toHaveCount(2);
    await page.getByRole('button', { name: 'Previous page', exact: true }).click();
    await expect(page.getByRole('img', { name: 'Page 1', exact: true })).toBeVisible();
  }
});

test('a failed word lookup on a page is said while Vocabulary is closed, and Retry brings the words @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageFaults = { lookup: true }; });
  await start(page, false, null, false, false, darkQuartz(), 'untracked', false);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Words on this page couldn’t be looked up.');
  await page.evaluate(() => { window.__imageFaults = {}; });
  await notice.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test('an area with too much text says so and what to do, although there is nothing to retry @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageFaults = { longText: true }; });
  await start(page, false, null, false, false, darkQuartz(), 'untracked', false);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Too much text to look up at once. Select a smaller area.');
  await expect(notice.getByRole('button')).toHaveCount(0);
});

for (const touch of [false, true]) {
test.describe(touch ? 'on a touch screen' : 'with a pointer', () => {
  test.use({ hasTouch: touch, isMobile: touch, viewport: touch ? { width: 390, height: 844 } : { width: 1280, height: 900 } });
  test('a failed recognition stands beside the page, not over it @reader @ocr', async ({ page }, testInfo) => {
    await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageOcrInitial = { fail: 'cancelled' }; });
    await start(page, false, null, false, false, initialTheme, 'untracked', false);
    const notice = page.getByTestId('reader-status-notice');
    await expect(notice.getByRole('alert')).toHaveText('Text recognition didn’t finish.');
    const shown = page.getByRole('img', { name: 'Page 1', exact: true });
    await expect.poll(async () => {
      const [text, picture] = [await notice.boundingBox(), await shown.boundingBox()];
      return !!text && !!picture && picture.y + picture.height <= text.y;
    }).toBe(true);
    await page.screenshot({ path: testInfo.outputPath(`reader-recognition-failed-${touch ? 390 : 1280}.png`) });
    await notice.getByRole('button', { name: 'Retry', exact: true }).click();
    await expect(notice).toHaveCount(0);
  });
});
}

test('an open strip control is not faint, and the open page in the rail keeps its mark @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page, false, null, false, false, darkQuartz());
  const options = page.getByRole('button', { name: 'View options', exact: true });
  const ink = () => options.getByText('View options', { exact: true }).evaluate(node => getComputedStyle(node).color);
  const rest = await ink();
  await options.click();
  await expect(options).toHaveAttribute('aria-expanded', 'true');
  await page.mouse.move(640, 450);
  await expect.poll(ink).not.toBe(rest);
  await options.click();
  const open = page.getByTestId('reader-page-rail').getByRole('button', { name: /^Page 1(,|$)/ });
  const look = () => open.evaluate(node => { const style = getComputedStyle(node); return { edge: style.borderTopColor, shadow: style.boxShadow, filter: style.filter }; });
  await page.mouse.move(640, 450);
  const resting = await look();
  await open.hover();
  await expect.poll(async () => (await look()).shadow).not.toBe(resting.shadow);
  const hovered = await look();
  expect(hovered.edge).toBe(resting.edge);
  await page.screenshot({ path: testInfo.outputPath('reader-rail-hover-dark-1280.png') });
  await page.mouse.down();
  await expect.poll(async () => (await look()).filter).not.toBe(hovered.filter);
  expect((await look()).edge).toBe(resting.edge);
  await page.mouse.up();
});

for (const width of [1280, 390]) {
test(`recognition that isn't available here is reported in the status strip with its setup route at ${width}px @reader @ocr`, async ({ page }) => {
  await page.setViewportSize({ width, height: width === 390 ? 844 : 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageProviders = []; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Text recognition isn’t available on this device.');
  await notice.getByRole('button', { name: 'Settings', exact: true }).click();
  await expect(page).toHaveURL(/\/settings\?section=components/);
});
}

test('a page opens although the app could not be asked about text recognition, and Retry recognizes it @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageFaults = { providers: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  const notice = page.getByTestId('reader-status-notice');
  await expect(notice.getByRole('alert')).toHaveText('Couldn’t check whether text recognition is installed.');
  await page.getByRole('button', { name: 'Crop: Off', exact: true }).hover();
  await expect(page.getByTestId('tooltip')).toContainText('Couldn’t check whether text recognition is installed.');
  await page.evaluate(() => { window.__imageFaults = {}; });
  await notice.getByRole('button', { name: 'Retry', exact: true }).click();
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test('the page rail lists every page of the collection, not only the loaded window, and marks the visible page @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageWindowSize = 1; });
  await start(page);
  const rail = page.getByTestId('reader-page-rail');
  const entry = (number: number) => rail.getByRole('button', { name: new RegExp(`^Page ${number}(,|$)`) });
  await expect(rail.getByRole('button')).toHaveCount(3);
  await expect(entry(1)).toHaveAttribute('aria-pressed', 'true');
  await entry(3).click();
  await expect(page.getByTestId('reader-position')).toHaveText('3/3');
  await expect(entry(3)).toHaveAttribute('aria-pressed', 'true');
  await expect(entry(1)).toHaveAttribute('aria-pressed', 'false');
});

test('Crop is unavailable, with its reason, when no recognition provider is set up @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageProviders = []; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await expect(page.getByTestId('reader-status-notice').getByRole('alert')).toBeVisible();
  const crop = page.getByRole('button', { name: 'Crop: Off', exact: true });
  await expect(crop).toBeDisabled();
  await crop.hover();
  await expect(page.getByTestId('tooltip')).toContainText('Text recognition isn’t available on this device.');
});

for (const developer of [true, false]) {
test(`recognized regions are outlined on the page only in developer mode (${developer ? 'on' : 'off'}) @reader @ocr`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(on => localStorage.setItem('mlearn.developerMode', String(on)), developer);
  await start(page, false, null, false, false, darkQuartz());
  const outlines = canvas(page).locator('canvas[data-ocr-debug]');
  // What recognized the page is a name for developers only.
  await expect(page.getByText('Fixture on-device provider')).toHaveCount(developer ? 1 : 0);
  if (!developer) { await expect(outlines).toHaveCount(0); return; }
  await expect(outlines.first()).toBeVisible();
  // The outline is painted on its recognized region: the pixel at the region's corner is drawn.
  const region = (await canvas(page).locator('[data-ocr-region]').first().boundingBox())!;
  const drawing = (await outlines.first().boundingBox())!;
  const painted = () => outlines.first().evaluate((node, [x, y]) => {
    if (!(node instanceof HTMLCanvasElement)) throw new Error('Expected the region drawing canvas');
    const scale = node.width / node.getBoundingClientRect().width;
    const pixels = node.getContext('2d')!.getImageData(Math.round(x * scale) - 2, Math.round(y * scale) - 2, 5, 5).data;
    return pixels.some((value, index) => index % 4 === 3 && value > 0);
  }, [region.x - drawing.x, region.y - drawing.y]);
  await expect.poll(painted).toBe(true);
  await page.screenshot({ path: testInfo.outputPath('reader-debug-regions-dark-1280.png') });
});
}

test('narrow image fit keeps a real source and its interactive region inside the viewport @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 393, height: 852 });
  await start(page);
  const image = await page.getByRole('img', { name: 'Page 1', exact: true }).boundingBox();
  const word = await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).boundingBox();
  expect(image).not.toBeNull(); expect(word).not.toBeNull();
  expect(word!.x).toBeGreaterThanOrEqual(image!.x);
  expect(word!.y).toBeGreaterThanOrEqual(image!.y);
  expect(word!.x + word!.width).toBeLessThanOrEqual(image!.x + image!.width + 1);
  expect(word!.y + word!.height).toBeLessThanOrEqual(image!.y + image!.height + 1);
  await page.screenshot({ path: testInfo.outputPath('image-reader-narrow.png') });
});

for (const width of [1080, 393]) {
test(`Inspector sense selection stays beside its heading and captures the chosen meaning at ${width}px @reader @inspector @material`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page, false, null, false, true);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  // The senses to choose between sit under the one-line gloss at rest; Inspect stays closed.
  await expect(inspector.getByRole('button', { name: 'Inspect', exact: true })).toHaveAttribute('aria-expanded', 'false');
  const first = inspector.getByRole('button', { name: /^Sense 1:/ });
  const second = inspector.getByRole('button', { name: /^Sense 2:/ });
  await expect(second).toBeVisible();
  const heading = await inspector.getByText('place', { exact: true }).boundingBox();
  const selector = await second.boundingBox();
  if (!heading || !selector) throw new Error('Sense category and selection must be laid out');
  await page.screenshot({ path: testInfo.outputPath('inspector-sense-selection.png') });
  // A sense row sits under its category line, so choosing a meaning needs no separate button.
  expect(selector.y + selector.height / 2).toBeGreaterThan(heading.y + heading.height);
  await first.focus();
  await page.keyboard.press('Enter');
  await expect(first).toHaveAttribute('aria-pressed', 'true');
  await second.focus();
  await page.keyboard.press('Enter');
  await expect(second).toHaveAttribute('aria-pressed', 'true');
  await expect(first).toHaveAttribute('aria-pressed', 'false');
  // A further context for an existing card is a rarer action in the More menu.
  await chooseMoreAction(page, 'Recapture');
  const footer = page.getByTestId('inspector-footer');
  await expect(footer.getByRole('button', { name: 'mLearn', exact: true })).toBeInViewport({ ratio: 1 });
  await expect(footer.getByRole('button', { name: 'Explain', exact: true })).toBeInViewport({ ratio: 1 });
  // The word was saved before, so its card says nothing about this capture; the request itself does.
  const sent = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'capture_materials'));
  await expect.poll(async () => (await sent()).length).toBe(1);
  const captures = await sent();
  expect(captures[0]).toMatchObject({ batch: { commands: [{ content: {
    sense: { dot: 'sense:place', heading: 'place', labels: ['place'], texts: ['Tokyo metropolitan area'], examples: [], notes: [], language: 'en', from: null },
    meaning: 'Tokyo metropolitan area',
    source: { sourceId: 'scan-book' },
  } }] } });
  await page.screenshot({ path: testInfo.outputPath('inspector-saved-actions.png') });
});

test(`Inspector captures the only meaning of a single-sense entry at ${width}px @reader @inspector @material`, async ({ page }) => {
  // Given an entry whose dictionary offers exactly one sense.
  await page.setViewportSize({ width, height: 900 });
  await start(page, false, null, false, 'one');
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  // Then there is no choice to make, and a capture keeps that whole sense rather than the summary.
  await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
  // The line under the title is that meaning, and it is said once.
  await expect(inspector.getByText('place', { exact: true })).toBeVisible();
  await expect(inspector.getByText('Tokyo metropolitan area', { exact: true })).toHaveCount(1);
  await expect(inspector.getByRole('button', { name: /^Sense \d/ })).toHaveCount(0);
  await chooseMoreAction(page, 'Recapture');
  await expect(page.getByTestId('inspector-footer').getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
  // The word was saved before, so its card says nothing about this capture; the request itself does.
  const sent = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'capture_materials'));
  await expect.poll(async () => (await sent()).length).toBe(1);
  const captures = await sent();
  expect(captures[0]).toMatchObject({ batch: { commands: [{ content: {
    sense: { dot: 'sense:place', heading: 'place', labels: ['place'], texts: ['Tokyo metropolitan area'], examples: [], notes: [], language: 'en', from: null },
    meaning: 'Tokyo metropolitan area',
  } }] } });
});

test(`Inspector footer keeps primary actions visible and secondary actions reachable at ${width}px @reader @inspector @material`, async ({ page }, testInfo) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  const details = inspector.getByRole('button', { name: 'Inspect', exact: true });
  await expect(details).toHaveAttribute('aria-expanded', 'false');
  await expect(inspector.getByRole('button', { name: 'Related', exact: true })).toHaveCount(0);
  await expect(inspector.getByRole('button', { name: 'Known', exact: true })).toBeVisible();
  await page.screenshot({ path: testInfo.outputPath(`inspector-default-${width}.png`) });
  await details.click();
  await expect(details).toHaveAttribute('aria-expanded', 'true');
  await expect(inspector.getByRole('button', { name: 'Related', exact: true })).toBeVisible();
  const relationships = inspector.getByRole('button', { name: 'Related', exact: true });
  const labelBounds = await relationships.getByText('Related', { exact: true }).boundingBox();
  const disclosureBounds = await relationships.locator('svg').boundingBox();
  if (!labelBounds || !disclosureBounds) throw new Error('Disclosure label or control has no visible bounds');
  expect(disclosureBounds.x).toBeGreaterThanOrEqual(labelBounds.x + labelBounds.width);
  await page.screenshot({ path: testInfo.outputPath(`inspector-details-${width}.png`) });
  await details.click();
  const footer = page.getByTestId('inspector-footer');
  // The golden footer: a word with no claim, Review evidence or inference shows no knowledge state,
  // only the green Known action beside the saved card and Explain.
  await expect(inspector.getByTestId('knowledge-state')).toHaveCount(0);
  await expect(footer.getByRole('button', { name: 'Known', exact: true })).toHaveText('Known');
  const card = footer.getByRole('button', { name: 'mLearn', exact: true });
  await expect(card).toBeInViewport();
  // Known, the card and Explain are labelled actions in one row with the More menu, at every width.
  const more = footer.getByRole('button', { name: 'More actions', exact: true });
  const actions = footer.getByRole('button');
  await expect(actions).toHaveCount(4);
  const geometry = await actions.evaluateAll(nodes => nodes.map(node => ({
    top: node.getBoundingClientRect().top, look: getComputedStyle(node).backgroundImage, text: node.textContent, icon: node.querySelector('svg') !== null && !!node.textContent })));
  // Every action shares one row, on a phone too.
  const rows = geometry.map(action => action.top).sort((a, b) => a - b)
    .reduce((count, top, index, tops) => index && top - tops[index - 1] >= 8 ? count + 1 : count, 1);
  expect(rows).toBe(1);
  expect(geometry.filter(action => action.icon)).toHaveLength(3);
  expect(geometry.filter(action => action.look.includes('linear-gradient'))).toHaveLength(3);
  expect(geometry.filter(action => action.text)).toHaveLength(3);
  const overflow = await footer.evaluate(node => node.scrollWidth > node.clientWidth);
  expect(overflow).toBe(false);
  const explain = footer.getByRole('button', { name: 'Explain', exact: true });
  await expect(explain).toBeInViewport({ ratio: 1 });
  await details.click();
  const secondary = ['Adjust knowledge', 'Recapture', 'Exclude capture 東京', 'Edit before capture', 'Copy selected text', 'Copy context',
    'Propose Material', 'Dictionary source'];
  await more.click();
  for (const name of secondary) await expect(page.getByRole('menuitem', { name, exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(more).toBeFocused();
  for (const action of [card, explain, more]) {
    await expect(action).toBeVisible();
    await action.focus();
    const trailing = await action.boundingBox();
    const viewport = await footer.boundingBox();
    if (!trailing || !viewport) throw new Error('Inspector footer geometry is unavailable');
    expect(trailing.x).toBeGreaterThanOrEqual(viewport.x);
    // Scroll offsets round fractional CSS widths; compare the painted pixel edge.
    const scale = await page.evaluate(() => window.devicePixelRatio);
    expect(Math.round((trailing.x + trailing.width) * scale))
      .toBeLessThanOrEqual(Math.round((viewport.x + viewport.width) * scale));
  }
  // Each dialog returns focus to the action that opened it.
  await chooseMoreAction(page, 'Edit before capture');
  const editor = page.getByRole('dialog', { name: 'Save', exact: true });
  await expect(editor).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(editor).toBeHidden();
  await expect(more).toBeFocused();
  await chooseMoreAction(page, 'Propose Material');
  const proposals = page.getByRole('dialog', { name: 'Material proposals', exact: true });
  await expect(proposals).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(proposals).toBeHidden();
  await expect(more).toBeFocused();
  if (width === 1080) {
    await page.setViewportSize({ width: 393, height: 900 });
    const close = page.getByRole('button', { name: 'Close Inspector', exact: true });
    await expect(close).toBeInViewport();
    const panel = await page.getByTestId('inspector-panel').boundingBox();
    if (!panel) throw new Error('Resized Inspector geometry is unavailable');
    expect(panel.x).toBeGreaterThanOrEqual(0);
    expect(panel.x + panel.width).toBeLessThanOrEqual(393);
  }
  await page.screenshot({ path: testInfo.outputPath(`inspector-footer-${width}.png`) });
});

test(`the Inspector's Known action reads as an action and Copy lives in a quiet More menu at ${width}px @reader @inspector`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  const footer = page.getByTestId('inspector-footer');
  const known = footer.getByRole('button', { name: 'Known', exact: true });
  const more = footer.getByRole('button', { name: 'More actions', exact: true });
  await expect(more).toBeVisible();
  // An untracked word shows no state, so the green Known can only be the action.
  await expect(inspector.getByTestId('knowledge-state')).toHaveCount(0);
  const look = (control: Locator) => control.evaluate(node => {
    const style = getComputedStyle(node);
    return JSON.stringify([style.backgroundColor, style.backgroundImage, style.filter, style.boxShadow]);
  });
  const fill = (control: Locator) => control.evaluate(node =>
    [getComputedStyle(node).backgroundColor, getComputedStyle(node).backgroundImage]);
  await page.mouse.move(0, 0);
  const rest = await look(known);
  // Known has a live hover surface, and pressing it looks different again.
  await known.hover();
  await expect.poll(() => look(known)).not.toBe(rest);
  const hovered = await look(known);
  await page.mouse.down();
  await expect.poll(() => look(known)).not.toBe(hovered);
  await page.mouse.move(0, 0);
  await page.mouse.up();
  // More is quiet: no fill at rest, the control surface only under the pointer.
  await expect.poll(() => fill(more)).toEqual(['rgba(0, 0, 0, 0)', 'none']);
  await more.hover();
  await expect.poll(() => fill(more)).not.toEqual(['rgba(0, 0, 0, 0)', 'none']);
  // Copy is not a footer button at any width: it is in More, and it copies the selection.
  await expect(footer.getByRole('button', { name: 'Copy selected text', exact: true })).toHaveCount(0);
  await more.click();
  await page.getByRole('menuitem', { name: 'Copy selected text', exact: true }).click();
  await expect(footer.getByText('Copied.', { exact: true })).toBeVisible();
  const copies = await page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'copy_text'));
  expect(copies).toEqual([{ type: 'copy_text', text: '東京' }]);
});

test(`a pressed Inspector control looks different from a hovered one at ${width}px @reader @inspector`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  const footer = page.getByTestId('inspector-footer');
  await expect(footer.getByRole('button', { name: 'More actions', exact: true })).toBeVisible();
  const controls = [inspector.getByRole('button', { name: 'Inspect', exact: true }), ...await footer.getByRole('button').all()];
  // Fill, filter and shadow only: scale alone is not a visible press.
  const look = (control: Locator) => control.evaluate(node => {
    const style = getComputedStyle(node);
    return [style.filter, style.boxShadow, style.backgroundColor, style.backgroundImage].join(' | ');
  });
  for (const control of controls) {
    await control.hover();
    const hovered = await look(control);
    await page.mouse.down();
    await expect.poll(() => look(control), { message: await control.getAttribute('aria-label') ?? 'control' }).not.toBe(hovered);
    await page.mouse.move(0, 0);
    await page.mouse.up();
  }
});

test(`a failed Copy reports below the Inspector footer actions without moving them at ${width}px @reader @inspector`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const footer = page.getByTestId('inspector-footer');
  const actions = footer.getByRole('button');
  await expect(footer.getByRole('button', { name: 'More actions', exact: true })).toBeVisible();
  // Positions inside the footer: the panel itself may grow from its anchored edge.
  const layout = () => footer.evaluate(node => {
    const origin = node.getBoundingClientRect();
    return [...node.querySelectorAll('[role="button"]')].filter(button => !['Details', 'Copy again'].includes(button.getAttribute('aria-label') ?? ''))
      .map(button => { const box = button.getBoundingClientRect(); return [box.x - origin.x, box.y - origin.y, box.width, box.height]; });
  });
  const before = await layout();
  await page.evaluate(() => Reflect.set(window, '__copyFails', true));
  await footer.getByRole('button', { name: 'More actions', exact: true }).click();
  await page.getByRole('menuitem', { name: 'Copy selected text', exact: true }).click();
  const message = footer.getByText('The text wasn’t copied.', { exact: true });
  await expect(message).toBeVisible();
  await expect(message).toBeInViewport({ ratio: 1 });
  expect(await layout()).toEqual(before);
  const bottom = Math.max(...(await actions.evaluateAll(nodes => nodes.map(node => node.getBoundingClientRect().bottom))).slice(0, before.length));
  expect((await message.boundingBox())?.y ?? 0).toBeGreaterThanOrEqual(bottom - 1);
  await expect(footer.getByRole('button', { name: 'Details', exact: true })).toHaveCount(0);
  // The failure offers its one recovery beside it.
  await page.evaluate(() => Reflect.set(window, '__copyFails', false));
  await footer.getByRole('button', { name: 'Copy again', exact: true }).click();
  await expect(footer.getByText('Copied.', { exact: true })).toBeVisible();
  await expect(message).toHaveCount(0);
});

test(`Explain without a text provider says so beside the action instead of opening a dialog at ${width}px @reader @inspector`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const footer = page.getByTestId('inspector-footer');
  await footer.getByRole('button', { name: 'Explain', exact: true }).click();
  await expect(footer.getByText('Explanations need a text provider, and none is set up.', { exact: true })).toBeVisible();
  await expect(page.getByRole('dialog', { name: /^AI Explanation/ })).toHaveCount(0);
  await expect(footer.getByRole('button', { name: /Retry/ })).toHaveCount(0);
  await footer.getByRole('button', { name: 'Set up provider', exact: true }).click();
  await expect(page.getByRole('dialog', { name: 'Conversation provider', exact: true })).toBeVisible();
  await expect(page).toHaveURL(/\/reader/);
});

test(`a failed capture keeps the Inspector footer in place and retries beside it at ${width}px @reader @inspector @material`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await page.addInitScript(() => { Reflect.set(window, '__captureEligible', true); Reflect.set(window, '__captureFails', true); });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const footer = page.getByTestId('inspector-footer');
  const save = footer.getByRole('button', { name: 'Save 東京', exact: true });
  const named = ['Known', 'Save 東京', 'Explain', 'More actions'];
  // Positions inside the footer: a phone drawer grows from its bottom edge when the notice appears.
  const layout = async () => {
    const origin = await footer.boundingBox();
    if (!origin) throw new Error('Inspector footer is not laid out');
    return Promise.all(named.map(async name => {
      const box = await footer.getByRole('button', { name, exact: true }).boundingBox();
      return box && [box.x - origin.x, box.y - origin.y, box.width, box.height];
    }));
  };
  await expect(save).toHaveText('Save');
  const before = await layout();
  await save.click();
  const notice = footer.getByRole('alert');
  await expect(notice).toHaveText('This word wasn’t saved.');
  // Save stays where it was; the Retry sits with the failure, not in place of the action.
  expect(await layout()).toEqual(before);
  await page.evaluate(() => Reflect.set(window, '__captureFails', false));
  await footer.getByRole('button', { name: 'Retry capture 東京', exact: true }).click();
  await expect(footer.getByRole('button', { name: 'mLearn', exact: true })).toBeVisible();
  await expect(notice).toHaveCount(0);
});

test(`Escape dismisses Knowledge before its Inspector at ${width}px @reader @inspector @knowledge`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  await start(page);
  const word = canvas(page).getByRole('button', { name: '東京: untracked', exact: true });
  await word.click();
  const inspector = page.getByTestId('inspector-panel');
  // An unassessed word has no knowledge state; its claims open from the More menu, where focus returns.
  await inspector.getByRole('button', { name: 'Inspect', exact: true }).click();
  const more = inspector.getByRole('button', { name: 'More actions', exact: true });
  await more.click();
  await page.getByRole('menuitem', { name: 'Adjust knowledge', exact: true }).click();
  const claim = inspector.getByRole('button', { name: 'Mark Reading as known', exact: true });
  await claim.focus();
  await page.keyboard.press('Escape');
  await expect(claim).toHaveCount(0);
  await expect(inspector).toBeVisible();
  await expect(more).toBeFocused();
  await page.keyboard.press('Escape');
  await expect(inspector).toHaveCount(0);
  await expect(word).toBeFocused();
});
}

test('nested capture focus wrap reveals its action without moving the source @reader @inspector @material', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 420, height: 560 });
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  const inspector = page.getByTestId('inspector-panel');
  const author = inspector.getByRole('button', { name: 'More actions', exact: true });
  await chooseMoreAction(page, 'Edit before capture');
  const dialog = page.getByRole('dialog', { name: 'Save', exact: true });
  const close = dialog.getByRole('button', { name: 'Close', exact: true });
  await expect(close).toBeFocused();
  const sourceScroll = await page.evaluate(() => ({ x: scrollX, y: scrollY }));

  await page.keyboard.press('Shift+Tab');
  const last = dialog.getByRole('button', { name: 'Import video', exact: true });
  await expect(last).toBeFocused();
  await expect(last).toBeInViewport({ ratio: 1 });
  await expect(close).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => ({ x: scrollX, y: scrollY }))).toEqual(sourceScroll);
  await page.keyboard.press('Tab');
  await expect(close).toBeFocused();
  await page.keyboard.press('Tab');
  const save = dialog.getByRole('button', { name: 'Save Material', exact: true });
  await expect(save).toBeFocused();
  await expect(save).toBeInViewport({ ratio: 1 });
  await expect(close).toBeInViewport({ ratio: 1 });
  expect(await page.evaluate(() => ({ x: scrollX, y: scrollY }))).toEqual(sourceScroll);
  await page.screenshot({ path: testInfo.outputPath('nested-capture-focus-wrap.png') });
  await page.keyboard.press('Escape');
  await expect(inspector).toBeVisible();
  await expect(author).toBeFocused();
});

test('source Inspector secondary capture actions remain readable on the media panel @reader @inspector @material', async ({ page }, testInfo) => {
  await start(page);
  await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).click();
  await page.getByTestId('inspector-panel').getByRole('button', { name: 'More actions', exact: true }).click();
  await expect(page.getByRole('menuitem', { name: 'Exclude capture 東京', exact: true })).toBeVisible();
  expect((await new AxeBuilder({ page }).include('[data-testid="inspector-panel"]')
    .withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze()).violations).toEqual([]);
  await page.screenshot({ path: testInfo.outputPath('image-reader-capture-contrast.png') });
});

test('publisher concealment changes only its actual pixel region and keyboard reveal preserves original source data @reader', async ({ page }, testInfo) => {
  await start(page);
  const region = page.locator('[data-ocr-reading="reading-0"]');
  const original = await region.screenshot();
  const source = await page.getByRole('img', { name: 'Page 1', exact: true }).getAttribute('src');
  const admitted = await page.evaluate(() => window.__imageReaderRequests.length);
  await (await pageTools(page)).getByRole('button', { name: 'Cover printed readings', exact: true }).click();
  // Close View options so the compared page has the same layout as the original capture.
  await page.getByTestId('reader-recognition-panel').getByRole('button', { name: 'Close View options', exact: true }).click();
  const reveal = page.getByRole('button', { name: 'Reveal reading annotation', exact: true });
  await expect(reveal).toBeVisible();
  const concealed = await region.screenshot({ path: testInfo.outputPath('publisher-reading-concealed.png') });
  expect(concealed.equals(original)).toBe(false);
  await reveal.focus();
  await page.keyboard.press('Enter');
  await expect(page.getByRole('button', { name: 'Hide reading annotation: とうきょう', exact: true })).toHaveAttribute('aria-pressed', 'true');
  await page.keyboard.press('Tab');
  expect((await region.screenshot({ path: testInfo.outputPath('publisher-reading-revealed.png') })).equals(original)).toBe(true);
  await expect(page.getByRole('img', { name: 'Page 1', exact: true })).toHaveAttribute('src', source!);
  expect(await page.evaluate(offset => window.__imageReaderRequests.slice(offset)
    .filter(request => ['complete_ocr', 'correct_ocr', 'analyze_ocr'].includes(String(request.type))), admitted)).toEqual([]);
});

test('held image lens samples original pixels, wheel zoom is transient and release restores source interactions @reader', async ({ page }, testInfo) => {
  await start(page);
  const word = await canvas(page).getByRole('button', { name: '東京: untracked', exact: true }).boundingBox();
  expect(word).not.toBeNull();
  await page.mouse.move(word!.x + word!.width / 2, word!.y + word!.height / 2);
  await page.keyboard.down('z');
  const lens = page.getByRole('img', { name: 'Source image magnifier', exact: true });
  await expect(lens).toBeVisible();
  await expect(lens).toHaveAttribute('aria-busy', 'false');
  await expect(lens).toContainText('2.0x');
  await page.screenshot({ path: testInfo.outputPath('native-pixel-source-lens.png') });
  await page.mouse.wheel(0, -10);
  await expect(lens).toHaveAttribute('aria-busy', 'false');
  await expect(lens).toContainText('2.3x');
  await page.keyboard.up('z');
  await expect(lens).toHaveCount(0);
  await expect(canvas(page).getByRole('button', { name: '東京: untracked', exact: true })).toBeVisible();
  await page.keyboard.down('z');
  await expect(lens).toContainText('2.0x');
  await page.keyboard.up('z');
  expect(await page.evaluate(() => window.__imageReaderRequests.some(request =>
    request.type === 'image_page_uri' && request.crop !== null))).toBe(false);
});

test('pending availability leaves a short source word on one readable line @reader', async ({ page }, testInfo) => {
  await page.setViewportSize({ width: 320, height: 850 });
  await start(page);
  await page.evaluate(() => { window.__imageEligibilityControl.hold = true; });
  const entered = page.evaluate(() => window.__imageEligibilityControl.entered);
  await page.getByRole('button', { name: 'Show vocabulary', exact: true }).click();
  await entered;
  const words = page.getByTestId('reader-side-panel');
  try {
    await expect(words.getByText('Checking capture availability…', { exact: true })).toBeVisible();
    const lines = await words.getByRole('button', { name: '東京: untracked', exact: true }).evaluate(node => {
      const text = document.createTreeWalker(node, NodeFilter.SHOW_TEXT);
      const tops = new Set<number>();
      for (let current = text.nextNode(); current; current = text.nextNode()) {
        if (!current.textContent?.trim()) continue;
        const range = document.createRange();
        range.selectNodeContents(current);
        for (const rect of range.getClientRects()) {
          if (rect.width && rect.height) tops.add(Math.round(rect.top * 100) / 100);
        }
      }
      return tops.size;
    });
    await page.screenshot({ path: testInfo.outputPath('pending-source-word.png') });
    expect(lines).toBe(1);
  } finally {
    await page.evaluate(() => { window.__imageEligibilityControl.hold = false; window.__imageEligibilityControl.release?.(); });
  }
  await expect(words.getByRole('button', { name: /: Open saved 東京$/ })).toBeVisible();
});

for (const viewport of [{ name: 'desktop', width: 1280, height: 900 }, { name: 'narrow', width: 390, height: 844 }]) {
test(`page word operations reuse shared capture and Inspector and locate the exact original token on ${viewport.name} @reader @inspector @material`, async ({ page }, testInfo) => {
  await page.setViewportSize(viewport);
  await start(page);
  const words = await openVocabulary(page);
  await expect(words.getByRole('button', { name: /: Open saved 東京$/ })).toBeVisible();
  if (viewport.name === 'desktop') {
    const source = page.getByRole('document', { name: 'Image pages' });
    await expect(source).toBeVisible();
    await expect.poll(async () => {
      const content = await source.boundingBox();
      const panel = await words.boundingBox();
      return content && panel ? content.x + content.width <= panel.x : false;
    }).toBe(true);
  }
  await page.screenshot({ path: testInfo.outputPath('source-word-sidebar.png') });
  const token = words.getByRole('button', { name: '東京: untracked', exact: true });
  await token.click();
  await expect(page.getByTestId('inspector-panel')).toBeVisible();
  await expect(page.getByTestId('inspector-panel').getByText('Tokyo', { exact: true }).first()).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(words).toBeVisible();
  await expect(token).toBeFocused();
  await words.getByRole('button', { name: 'Recapture: Capture this context: 東京', exact: true }).click();
  const receipt = words.getByTestId('capture-receipt');
  await expect(receipt).toHaveText('Saved for review');
  await expect(receipt).toBeVisible();
  await page.setViewportSize({ width: viewport.width === 1280 ? 390 : 1280, height: viewport.height });
  await expect(receipt).toBeVisible();
  await page.setViewportSize(viewport);
  await expect(receipt).toBeVisible();
  // The card itself locates its word; its padding is outside every control it holds.
  await words.getByLabel('Locate 東京', { exact: true }).click({ position: { x: 6, y: 6 } });
  if (viewport.name === 'narrow') await expect(words).toBeHidden();
  else await expect(words).toBeVisible();
  const original = page.locator('[data-ocr-region="line-0"] [data-source-start="0"][data-source-end="6"]');
  await expect(original).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(page.getByTestId('reader-position')).toHaveText('1/3');
  await page.screenshot({ path: testInfo.outputPath('source-word-original-location.png') });
});
}

async function doublePage(page: Page) {
  await page.getByRole('combobox', { name: /^Page layout:/ }).click();
  await page.getByRole('option', { name: 'Double Page', exact: true }).click();
  await expect(page.getByRole('img', { name: /^Page [12]$/ })).toHaveCount(2);
}
/** Each page on screen, left to right, with its rounded corners (top left, top right, bottom right, bottom left). */
const sheets = (page: Page) => canvas(page).locator('[data-source-image]').evaluateAll(nodes => nodes.map(node => {
  const { left, right, top, bottom } = node.getBoundingClientRect();
  const style = getComputedStyle(node);
  return { id: node.getAttribute('data-source-image'), left, right, top, bottom,
    corners: [style.borderTopLeftRadius, style.borderTopRightRadius, style.borderBottomRightRadius, style.borderBottomLeftRadius].map(value => parseFloat(value) > 0) };
}).sort((a, b) => a.left - b.left));

for (const fit of ['Fit Height', 'Fit Width']) {
test(`two ordinary pages are one spread with one outer edge at ${fit} @reader`, async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page);
  await page.getByRole('combobox', { name: /^Image fit:/ }).click();
  await page.getByRole('option', { name: fit }).click();
  await doublePage(page);
  await expect.poll(async () => (await sheets(page)).map(sheet => sheet.corners))
    .toEqual([[true, false, false, true], [false, true, true, false]]);
  const [left, right] = await sheets(page);
  expect(Math.abs(left.right - right.left)).toBeLessThanOrEqual(0.5);
  expect(Math.abs(left.top - right.top) + Math.abs(left.bottom - right.bottom)).toBeLessThanOrEqual(0.5);
});
}

test('a page that is itself a wide picture keeps a small gap to its neighbour @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageWidePage = 1; });
  await start(page);
  await doublePage(page);
  await expect.poll(async () => (await sheets(page)).map(sheet => sheet.corners)).toEqual([[true, true, true, true], [true, true, true, true]]);
  const [left, right] = await sheets(page);
  expect(Math.round(right.left - left.right)).toBe(8);
  expect(Math.abs(left.top - right.top) + Math.abs(left.bottom - right.bottom)).toBeLessThanOrEqual(0.5);
});

test('in a right-to-left spread a crop and a word belong to the page under the pointer @reader @ocr @inspector', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page);
  await page.getByRole('combobox', { name: /^Page order:/ }).click();
  await page.getByRole('option', { name: 'Pages R→L', exact: true }).click();
  await doublePage(page);
  await expect.poll(async () => (await sheets(page)).map(sheet => sheet.id)).toEqual(['image-1', 'image-0']);
  const [second, first] = await sheets(page);
  for (const [text, sheet] of [['大阪', second], ['東京', first]] as const) {
    const word = (await canvas(page).getByRole('button', { name: `${text}: untracked`, exact: true }).boundingBox())!;
    expect(word.x).toBeGreaterThanOrEqual(sheet.left);
    expect(word.x + word.width).toBeLessThanOrEqual(sheet.right);
  }
  await page.getByTestId('reader-status').getByRole('button', { name: 'Crop: Off', exact: true }).click();
  const width = second.right - second.left, height = second.bottom - second.top;
  await page.mouse.move(second.left + width * 0.5, second.top + height * 0.5);
  await page.mouse.down();
  await page.mouse.move(second.left + width * 0.75, second.top + height * 0.6, { steps: 3 });
  await page.mouse.up();
  const cropped = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'recognize_image')
    .map(request => (request.request as OcrRequest)).map(({ resourceId, crop }) => ({ resourceId, crop })));
  await expect.poll(async () => (await cropped()).length).toBe(1);
  const [{ resourceId, crop }] = await cropped();
  expect(resourceId).toBe('image-1');
  expect(crop!.x).toBeCloseTo(0.5, 1); expect(crop!.width).toBeCloseTo(0.25, 1);
  expect(crop!.y).toBeCloseTo(0.5, 1); expect(crop!.height).toBeCloseTo(0.1, 1);
});

test('a wide Reader opens with its pages, without Vocabulary, and keeps the pages closed once the learner closed them @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await start(page);
  await expect(page.getByTestId('reader-page-rail')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Show vocabulary', exact: true })).toBeVisible();
  await page.getByRole('button', { name: 'Hide page rail', exact: true }).click();
  await expect(page.getByTestId('reader-page-rail')).toHaveCount(0);
  await page.reload();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await expect(page.getByTestId('reader-page-rail')).toHaveCount(0);
  await page.getByRole('button', { name: 'Show page rail', exact: true }).click();
  await page.reload();
  await expect(page.getByTestId('reader-image-ready')).toBeVisible();
  await expect(page.getByTestId('reader-page-rail')).toBeVisible();
});

test('each page of a spread says in its outer lower corner whether it is being recognized or waits @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0', 'image-1']; window.__imageOcrInitial = { hold: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await doublePage(page);
  const working = page.getByTestId('reader-recognizing'), waiting = page.getByTestId('reader-recognition-pending');
  await expect(working).toContainText('Recognizing…');
  await expect(waiting).toContainText('Pending…');
  await expect(page.getByTestId('reader-status-text')).toHaveText('Processing 1/2');
  const [left, right] = await sheets(page);
  const [first, second] = [(await working.boundingBox())!, (await waiting.boundingBox())!];
  expect(first.x - left.left).toBeGreaterThanOrEqual(0); expect(first.x - left.left).toBeLessThan(32);
  expect(right.right - second.x - second.width).toBeGreaterThanOrEqual(0); expect(right.right - second.x - second.width).toBeLessThan(32);
  expect(Math.abs(first.y + first.height - second.y - second.height)).toBeLessThanOrEqual(1);
});

test('missing text recognition is said once, also beside an open Vocabulary @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageProviders = []; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await openVocabulary(page);
  await expect(page.getByText('Text recognition isn’t available on this device.', { exact: true })).toHaveCount(1);
});

test('the narrow strip shows all of its controls while a page is recognized @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0']; window.__imageOcrInitial = { hold: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  const strip = page.getByTestId('reader-status');
  const state = strip.getByTestId('reader-status-text');
  await expect(state).toHaveText('Processing 1/1');
  const edge = (await state.boundingBox())!.x;
  for (const control of await strip.locator('button,[role="button"],[role="combobox"]').all()) {
    const box = (await control.boundingBox())!;
    expect(box.x + box.width, await control.getAttribute('aria-label') ?? '').toBeLessThanOrEqual(edge);
  }
  await page.getByRole('button', { name: 'More reader controls', exact: true }).click();
  await expect(page.getByRole('menuitem', { name: 'Crop' })).toBeVisible();
});

test('the rail keeps the pictures of the pages around the open one after a turn @reader', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageWindowSize = 1; });
  await start(page);
  const pictures = page.getByTestId('reader-page-rail').locator('img');
  await expect(pictures).toHaveCount(3);
  for (const [name, position] of [['Next page', '2/3'], ['Next page', '3/3'], ['Previous page', '2/3']]) {
    await page.getByRole('button', { name, exact: true }).click();
    await expect(page.getByTestId('reader-position')).toHaveText(position);
    await expect(pictures).toHaveCount(3);
  }
});

test('a turn away from a page being recognized takes its state along @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0', 'image-1']; window.__imageOcrInitial = { hold: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await expect(page.getByTestId('reader-recognizing')).toBeVisible();
  // The recognizer has not let go of the first page yet, so the second one waits.
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('2/3');
  await expect(page.getByTestId('reader-recognition-pending')).toHaveCount(1);
  await expect(page.getByTestId('reader-recognizing')).toHaveCount(0);
  await expect(page.getByTestId('reader-status-text')).toHaveText('Processing 1/1');
});

test('a turn starts recognition of the new page, not of the one just left again @reader @ocr', async ({ page }) => {
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.addInitScript(() => { window.__imageUnsaved = ['image-0', 'image-1']; window.__imageOcrInitial = { hold: true, yields: true }; });
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await page.evaluate(() => window.__imageOcrControl.entered);
  await page.getByRole('button', { name: 'Next page', exact: true }).click();
  await expect(page.getByTestId('reader-position')).toHaveText('2/3');
  const started = () => page.evaluate(() => window.__imageReaderRequests.filter(request => request.type === 'recognize_image')
    .map(request => (request.request as OcrRequest).resourceId));
  await expect.poll(async () => (await started()).at(-1)).toBe('image-1');
  expect(await started()).toEqual(['image-0', 'image-1']);
  await expect(page.getByTestId('reader-recognizing')).toBeVisible();
});

for (const wide of [false, true]) {
test(`a ${wide ? 'wide' : 'upright'} page and its state stay whole inside a phone window @reader @ocr`, async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.addInitScript(wide => {
    if (wide) window.__imageWidePage = 0;
    window.__imageUnsaved = ['image-0']; window.__imageOcrInitial = { hold: true };
  }, wide);
  await start(page, false, null, false, false, initialTheme, 'untracked', false);
  await expect(page.getByTestId('reader-recognizing')).toBeVisible();
  const area = (await page.getByTestId('reader-canvas').boundingBox())!;
  const inside = (box: { x: number; y: number; width: number; height: number }) => box.x >= area.x - 0.5 && box.y >= area.y - 0.5
    && box.x + box.width <= area.x + area.width + 0.5 && box.y + box.height <= area.y + area.height + 0.5;
  await expect.poll(async () => inside((await page.getByRole('img', { name: 'Page 1', exact: true }).boundingBox())!)).toBe(true);
  // The state is wholly on the page or wholly below it, never across its edge.
  await expect.poll(async () => {
    const [sheet] = await sheets(page);
    const state = (await page.getByTestId('reader-recognizing').boundingBox())!;
    return inside(state) && (state.y >= sheet.bottom || state.y + state.height <= sheet.bottom);
  }).toBe(true);
});
}
