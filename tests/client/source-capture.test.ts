/// <reference types="node" />
import test from 'node:test';
import type { TestContext } from 'node:test';
import assert from 'node:assert/strict';
import type { AnalysisBatch, Candidate, MaterialCreate, SourceAnchor, SourceRecord } from '@mlearn/contracts';
import { meaningLine } from '../../apps/client/src/features/linguistic/meaning';
import { captureSourcePage } from '../../apps/client/src/features/material/captureSource';
import { cueAnchor, emptyMaterial } from '../../apps/client/src/features/material/content';
import { prepareSourcePractice } from '../../apps/client/src/features/material/sourcePractice';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { resolve } from 'node:path';
import { expectFailure, failureNoticeStub } from './failure-notice-stub';

const source: SourceRecord = {
  id: 'video', title: 'Source', mediaPath: '/source.mp4', mediaRevision: 'media',
  subtitlePath: '/source.srt', subtitleRevision: 'subtitles', packageId: 'example.language',
  packageVersion: '1', positionMs: 1000, durationMs: 10000, subtitleOffsetMs: 500,
  subtitleOffsetRevision: 1, playbackRate: 1.25, inspectionTrigger: 'click', subtitleLimitations: [], audioTrack: null,
};

function fixture(count: number) {
  const words = Array.from({ length: count }, (_, index) => `word${index}`);
  let offset = 0;
  const tokens = words.map(text => {
    const start = offset; offset += text.length + 1;
    return { start, end: start + text.length, text, content: { kind: 'word' as const, candidates: [{ item: text, seen: [`form of ${text}`], hints: [`hint of ${text}`], link: null }] } };
  });
  const batch: AnalysisBatch = {
    sourceId: source.id, subtitleRevision: 'subtitles', packageId: source.packageId,
    packageVersion: '1', packageRevision: 'package',
    annotations: tokens.map(token => ({ cueIndex: 0, tokenStart: token.start, status: 'known' })),
    cues: [{ cue: { index: 0, startMs: 1500, endMs: 4000, text: words.join(' ') }, tokens }],
  };
  const captured: MaterialCreate[][] = [];
  const dictionary: Candidate[][] = [];
  let id = 0;
  const client: Parameters<typeof captureSourcePage>[0] = {
    meaningLine,
    async analyzeTranscript() { return batch; },
    async materialEligibility(items) {
      return items.map(item => ({ item, availability: { state: 'eligible' }, externalStorage: [] }));
    },
    async inspectItems(sourceId, subtitleRevision, packageRevision, words) {
      dictionary.push(words);
      return { sourceId, subtitleRevision, packageRevision, packageId: source.packageId, packageVersion: '1',
        items: words.map(({ item: itemId }) => ({ state: 'available', summary: {
          itemId, title: itemId, sound: null, reading: null, meaning: [`meaning of ${itemId}`], presentation: null,
        } })) };
    },
    prepareMaterial(content, distinct = false) {
      return { commandId: `command-${id++}`, content, distinct };
    },
    async captureMaterials({ commands }) {
      captured.push(commands);
      return commands.map(command => ({
        state: 'saved', commandId: command.commandId, materialId: `material-${command.commandId}`,
        committedRevision: 1, reused: false,
      }));
    },
  };
  return { client, batch, captured, dictionary };
}

test('whole-source capture batches eligible known words with canonical source and dictionary content', async () => {
  const { client, captured, dictionary } = fixture(14);
  const committed: number[] = [];
  const result = await captureSourcePage(client, source, null, new AbortController().signal, count => committed.push(count));
  assert.equal(result.saved, 14);
  assert.equal(result.next, 0);
  assert.equal(result.done, false);
  assert.deepEqual(dictionary.map(group => group.length), [6, 6, 2]);
  assert.deepEqual(dictionary[0]?.[0], { item: 'word0', seen: ['form of word0'], hints: ['hint of word0'], link: null });
  assert.deepEqual(committed, [6, 6, 2]);
  assert.equal(captured.flat().length, 14);
  const content = captured[0][0].content;
  assert.equal(content.meaning, 'meaning of word0');
  const locator = content.source?.locator;
  assert.ok(locator?.kind === 'video');
  assert.equal(locator.positionMs, 1000);
  assert.equal(locator.subtitleOffsetMs, 500);
  assert.equal(locator.playbackRate, 1.25);
});

test('whole-source capture passes over what the package says is no word to study', async () => {
  const { client, batch, captured } = fixture(3);
  batch.cues[0].tokens[1].notStudied = true;
  const result = await captureSourcePage(client, source, null, new AbortController().signal);
  assert.equal(result.saved, 2);
  assert.deepEqual(captured.flat().map(command => command.content.itemId), ['word0', 'word2']);
});

test('capture stores display text but anchors the untouched UTF-8 selection', async () => {
  const { client, batch, captured } = fixture(1);
  const raw = '思(おも)う';
  const end = new TextEncoder().encode(raw).length;
  const line = batch.cues[0];
  line.cue.text = raw + '。';
  line.tokens = [{ start: 0, end, text: raw, displayText: '思う', content: { kind: 'word' as const, candidates: [{ item: 'think', seen: [], link: null }] } },
    { start: end, end: end + 3, text: '。', content: { kind: 'text' as const } }];
  await captureSourcePage(client, source, null, new AbortController().signal);
  const { phrase, context, source: anchor } = captured[0][0].content;
  assert.equal(phrase, '思う');
  assert.equal(context, '思う。');
  assert.equal(anchor?.text, raw + '。');
  assert.ok(anchor?.locator.kind === 'video');
  assert.deepEqual([anchor.locator.selectionStart, anchor.locator.selectionEnd], [0, end]);
});

test('source capture skips saved/excluded targets and retains only failed original commands', async () => {
  const { client, captured } = fixture(14);
  client.materialEligibility = async items => items.map(item => ({
    item, availability: item.itemId === 'word0' ? { state: 'excluded' }
      : item.itemId === 'word1' ? { state: 'existing', materialId: 'existing', excluded: false }
        : { state: 'eligible' }, externalStorage: [],
  }));
  client.captureMaterials = async ({ commands }) => {
    captured.push(commands);
    return commands.map((command, index) => index === 0
      ? { state: 'failed', commandId: command.commandId, failure: { kind: 'busy' } }
      : { state: 'saved', commandId: command.commandId, materialId: command.commandId, committedRevision: 1, reused: false });
  };
  const result = await captureSourcePage(client, source, null, new AbortController().signal);
  assert.equal(captured.length, 1);
  assert.deepEqual(captured[0].map(command => command.content.itemId), ['word2', 'word3', 'word4', 'word5']);
  assert.equal(result.saved, 3);
  assert.equal(result.next, null);
  assert.deepEqual(result.failed, [captured[0][0]]);
});

test('cancelling during a durable group reports its commits and admits no following group', async () => {
  const { client, captured } = fixture(14);
  const controller = new AbortController();
  const original = client.captureMaterials;
  let admitted!: () => void;
  const admission = new Promise<void>(resolve => { admitted = resolve; });
  let release!: () => void;
  const completion = new Promise<void>(resolve => { release = resolve; });
  client.captureMaterials = async batch => { admitted(); await completion; return original(batch); };
  const committed: number[] = [];
  const run = captureSourcePage(client, source, null, controller.signal, count => committed.push(count));
  await admission;
  controller.abort();
  release();
  await assert.rejects(run, (error: unknown) => error instanceof Error && error.message.includes('stopped'));
  assert.equal(captured.length, 1);
  assert.deepEqual(committed, [6]);
});

test('changed source identity and nonadvancing pages cannot admit capture', async () => {
  const { client, batch, captured } = fixture(1);
  batch.packageVersion = 'changed';
  await assert.rejects(captureSourcePage(client, source, null, new AbortController().signal));
  batch.packageVersion = '1';
  await assert.rejects(captureSourcePage(client, source, 0, new AbortController().signal));
  assert.equal(captured.length, 0);
  batch.cues = [];
  assert.equal((await captureSourcePage(client, source, 0, new AbortController().signal)).done, true);
});

test('source practice includes unsaved eligible targets at native cue positions without creating Materials', async () => {
  const cue = { index: 3, startMs: 1500, endMs: 4000, text: '前 勇気 次' };
  const candidates = ['courage', 'next', 'excluded', 'unsaved'].map((itemId, index) => ({
    key: itemId, resolveCuePosition: true,
    content: { ...emptyMaterial(source.packageId), packageRevision: 'package', phrase: index ? '次' : '勇気', itemId,
      source: cueAnchor(source, cue, index ? { start: 11, end: 14 } : { start: 4, end: 10 }, 1000) },
  }));
  const positions: unknown[][] = [];
  const client: Parameters<typeof prepareSourcePractice>[0] = {
    async materialEligibility(items) {
      return items.map(item => ({ item, availability: item.itemId === 'unsaved' ? { state: 'eligible' }
        : { state: 'existing', materialId: item.itemId, excluded: item.itemId === 'excluded' }, externalStorage: [] }));
    },
    async cuePosition(...args) { positions.push(args); return 900; },
    async sourcePractice(packageId, packageRevision, items) {
      return items.map(item => ({ ...item, packageId, packageRevision, abilities: [`${packageId}:meaning`] }));
    },
    prepareReviewStart(mode) { return { kind: 'start', start: { commandId: 'start', sessionId: 'practice', mode } }; },
  };
  const command = await prepareSourcePractice(client, candidates, new AbortController().signal);
  assert.equal(command.kind, 'start');
  assert.ok(command.kind === 'start' && command.start.mode.kind === 'item_practice');
  const items = command.start.mode.items;
  assert.deepEqual(items.map(item => item.itemId), ['courage', 'next', 'unsaved']);
  assert.deepEqual(command.start.mode.scaffolds, ['source']);
  assert.deepEqual(positions, [[source.id, source.subtitleRevision, cue.index]]);
  const anchor = items[0].source;
  assert.ok(anchor?.locator.kind === 'video');
  assert.equal(anchor.text, cue.text);
  assert.equal(anchor.locator.positionMs, 900);
  assert.equal(anchor.locator.selectionStart, 4);
  assert.equal(anchor.locator.selectionEnd, 10);
  assert.equal(anchor.locator.subtitleOffsetMs, source.subtitleOffsetMs);
});

test('source practice preserves the Reader image selection and original region position', async () => {
  const anchor: SourceAnchor = { sourceId: 'image-source', contentRevision: 'images-1',
    packageId: source.packageId, packageVersion: '1', text: '前 勇気 次',
    locator: { kind: 'image', resourceId: 'page-1', pageIndex: 0, ocrRevision: 1,
      regionId: 'region', contextStart: 20, selectionStart: 4, selectionEnd: 10 } };
  const command = await prepareSourcePractice({
    async materialEligibility(items) { return items.map(item => ({
      item, availability: { state: 'existing', materialId: 'saved', excluded: false }, externalStorage: [],
    })); },
    async sourcePractice(packageId, packageRevision, items) {
      return items.map(item => ({ ...item, packageId, packageRevision, abilities: [`${packageId}:meaning`] }));
    },
    async cuePosition() { throw new Error('An image must not resolve a video cue.'); },
    prepareReviewStart(mode) { return { kind: 'start', start: { commandId: 'start', sessionId: 'practice', mode } }; },
  }, [{ key: 'courage', content: { ...emptyMaterial(source.packageId), packageRevision: 'package', itemId: 'courage', source: anchor } }],
  new AbortController().signal);
  assert.ok(command.kind === 'start' && command.start.mode.kind === 'item_practice');
  assert.deepEqual(command.start.mode.items[0].source, { ...anchor, text: '勇気',
    locator: { ...anchor.locator, contextStart: 24, selectionStart: 0, selectionEnd: 6 } });
});

test('source practice cancellation admits no session after an in-flight position read', { timeout: 5000 }, async () => {
  const controller = new AbortController();
  let entered!: () => void;
  const reading = new Promise<void>(resolve => { entered = resolve; });
  let release!: () => void;
  const completion = new Promise<void>(resolve => { release = resolve; });
  const candidate = { key: 'word', resolveCuePosition: true, content: { ...emptyMaterial(source.packageId), packageRevision: 'package',
    itemId: 'word', source: cueAnchor(source, { index: 0, startMs: 1500, endMs: 4000, text: 'word' }, { start: 0, end: 4 }, 1000) } };
  const pending = prepareSourcePractice({
    async materialEligibility(items) { return items.map(item => ({
      item, availability: { state: 'existing', materialId: 'saved', excluded: false }, externalStorage: [],
    })); },
    async cuePosition() { entered(); await completion; return 1000; },
    async sourcePractice() { throw new Error('Cancelled preparation must not run a native batch.'); },
    prepareReviewStart() { throw new Error('Cancelled preparation must not admit a session.'); },
  }, [candidate], controller.signal);
  await reading;
  controller.abort();
  release();
  await assert.rejects(pending, /preparation stopped/);
});

test('shared source practice retries the original admission after an uncertain reply', { timeout: 30000 }, async (t: TestContext) => {
  const bundle = await build({
    stdin: { contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { useSourcePractice } from './apps/client/src/features/material/useSourcePractice';
      import { emptyMaterial, cueAnchor } from './apps/client/src/features/material/content';
      import { createRuntimeClient } from './packages/runtime-client/src/client';
      const source = ${JSON.stringify(source)};
      window.mount = mode => {
        let next = 0, attempts = 0, reads = 0;
        const commands = [], receipts = new Map();
        const client = createRuntimeClient({
          commandId: () => 'command-' + next++,
          boundedReads: {
            begin: async () => 'source-read',
            execute: async (_id, raw) => {
              // 'grow' holds the first preparation open until the view's words have changed.
              if (mode === 'grow' && reads++ === 0) await new Promise(resolve => { window.releaseRead = resolve; });
              const request = JSON.parse(raw);
              return JSON.stringify({ type: 'source_practice', items: request.items.map(item => ({
                ...item, packageId: request.packageId, packageRevision: request.packageRevision,
                abilities: [request.packageId + ':meaning']
              })) });
            },
            cancel: async () => {},
          },
          execute: async raw => {
            const request = JSON.parse(raw);
            if (request.type === 'material_eligibility') return JSON.stringify({
              type: 'material_eligibility', items: request.items.map(item => ({
                item, availability: { state: 'existing', materialId: item.itemId === 'other' ? 'saved-other' : 'saved', excluded: false }, externalStorage: []
              }))
            });
            if (request.type !== 'review') throw new Error('Unexpected request: ' + request.type);
            const command = request.command;
            commands.push(structuredClone(command));
            const first = attempts++ === 0 && mode !== 'grow';
            if (first && mode === 'before') throw new Error('Rejected before commit');
            if (!receipts.has(command.start.commandId)) receipts.set(command.start.commandId, {
              commandId: command.start.commandId, committedRevision: 1, session: {
                id: command.start.sessionId, revision: 1, mode: command.start.mode,
                state: 'active', completed: 0, total: 1, encounter: null, canUndo: false
              }
            });
            if (first && mode !== 'before') throw new Error('Committed but reply rejected');
            return JSON.stringify({ type: 'review', commit: receipts.get(command.start.commandId) });
          }
        });
        const candidates = [{ key: 'word', content: { ...emptyMaterial(source.packageId), packageRevision: 'package',
          itemId: 'word', phrase: 'word', source: cueAnchor(source,
            { index: 0, startMs: 1500, endMs: 4000, text: 'word' }, { start: 0, end: 4 }, 1000) } }];
        window.practiceState = () => ({ commands, prepared: next, committed: receipts.size });
        function Fixture() {
          const [session, setSession] = React.useState('');
          const [visible, setVisible] = React.useState(true);
          const [replacement, setReplacement] = React.useState(false);
          const selection = replacement ? candidates.map(candidate => ({
            ...candidate, key: 'other', content: { ...candidate.content, itemId: 'other' }
          })) : candidates;
          const practice = useSourcePractice(client, visible ? selection : [], 'source', setSession);
          return <><button disabled={practice.pending} onClick={() => practice.start()}>Start</button>
            <button onClick={() => setVisible(value => !value)}>{visible ? 'Hide words' : 'Show words'}</button>
            <button onClick={() => setReplacement(true)}>Replace words</button>
            <span role="alert">{practice.error?.message}</span><span data-testid="failure-detail">{practice.error?.detail}</span><output>{session}</output></>;
        }
        createRoot(document.getElementById('root')).render(<Fixture />);
      };
    `, resolveDir: resolve('.'), loader: 'tsx' },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
  });
  const script = bundle.outputFiles[0];
  assert.ok(script);
  const browser = await chromium.launch({ headless: true });
  try {
    for (const mode of ['before', 'after', 'replacement', 'grow'] as const) await t.test(mode, async () => {
      const page = await browser.newPage();
      page.setDefaultTimeout(3000);
      try {
        await page.setContent('<div id="root"></div>');
        await page.addScriptTag({ content: script.text });
        await page.evaluate(mode => Reflect.get(window, 'mount')(mode), mode);
        await page.getByRole('button', { name: 'Start', exact: true }).click();
        if (mode === 'grow') {
          // The view's words change while the requested practice is still preparing (Reader
          // analysis of a later passage lands): the request starts with the current words.
          await page.waitForFunction(() => typeof Reflect.get(window, 'releaseRead') === 'function');
          await page.getByRole('button', { name: 'Replace words', exact: true }).click();
          await page.evaluate(() => Reflect.get(window, 'releaseRead')());
          await expect(page.locator('output')).not.toBeEmpty();
          await expect(page.getByRole('alert')).toBeEmpty();
          const state = await page.evaluate(() => Reflect.get(window, 'practiceState')());
          assert.equal(state.commands.length, 1);
          assert.equal(state.commands[0].start.mode.items[0].itemId, 'other');
          return;
        }
        await expect(page.getByRole('alert')).toHaveText('Practice couldn’t start.');
        await expect(page.getByTestId('failure-detail')).toBeEmpty();
        await page.getByRole('button', { name: 'Hide words', exact: true }).click();
        await page.getByRole('button', { name: 'Show words', exact: true }).click();
        await expect(page.getByRole('alert')).toHaveText('Practice couldn’t start.');
        await expect(page.getByTestId('failure-detail')).toBeEmpty();
        if (mode === 'replacement') {
          await page.getByRole('button', { name: 'Replace words', exact: true }).click();
          await expect(page.getByRole('alert')).toBeEmpty();
        }
        await page.getByRole('button', { name: 'Start', exact: true }).click();
        await expect(page.locator('output')).toHaveText(mode === 'replacement' ? 'command-3' : 'command-1');
        const state = await page.evaluate(() => Reflect.get(window, 'practiceState')());
        assert.equal(state.prepared, mode === 'replacement' ? 4 : 2);
        assert.equal(state.committed, mode === 'replacement' ? 2 : 1);
        assert.equal(state.commands.length, 2);
        if (mode === 'replacement') {
          assert.notDeepEqual(state.commands[1], state.commands[0]);
          assert.equal(state.commands[1].start.mode.items[0].itemId, 'other');
        } else assert.deepEqual(state.commands[1], state.commands[0]);
      } finally { await page.close(); }
    });
  } finally { await browser.close(); }
});

test('CaptureList retries uncertain writes with their prepared identities, separately from availability reads', { timeout: 30000 }, async (t: TestContext) => {
  // Only native presentation primitives are substituted; React, CaptureList and
  // the typed runtime client execute unchanged in an isolated browser.
  const bundle = await build({
    stdin: { contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { CaptureList } from './apps/client/src/features/material/CaptureList';
      import { Transcript } from './apps/client/src/features/watch/Transcript';
      import { TextEnvironment } from './apps/client/src/bootstrap/ViewPreferences';
      import { emptyMaterial, cueAnchor } from './apps/client/src/features/material/content';
      import { createRuntimeClient } from './packages/runtime-client/src/client';
      const source = ${JSON.stringify(source)};
      const analysis = ${JSON.stringify({ ...fixture(2).batch, packageRevision: 'a'.repeat(64) })};
      window.mount = (mode) => {
        let next = 0, attempts = 0, reads = 0;
        let openedMaterialId = null;
        const commands = [], receipts = new Map();
        const client = createRuntimeClient({
          commandId: () => 'command-' + next++,
          execute: async raw => {
            const request = JSON.parse(raw);
            if (request.type === 'analyze_transcript') return JSON.stringify({ type: 'analysis', batch: analysis });
            if (request.type === 'transcript') return JSON.stringify({ type: 'transcript', page: {
              sourceId: source.id, subtitleRevision: source.subtitleRevision,
              cues: analysis.cues.map(item => item.cue), nextIndex: null
            } });
            if (request.type === 'cue_position') return JSON.stringify({ type: 'cue_position', position: {
              sourceId: source.id, subtitleRevision: source.subtitleRevision, cueIndex: request.cueIndex, positionMs: 1000
            } });
            if (request.type === 'inspect_items') {
              if (mode === 'dictionary' && reads++ === 0) throw new Error('Source dictionary unavailable');
              return JSON.stringify({ type: 'dictionary', batch: {
              sourceId: source.id, subtitleRevision: source.subtitleRevision, packageId: source.packageId,
              packageVersion: source.packageVersion, packageRevision: analysis.packageRevision,
              items: request.words.map(({ item: itemId }) => ({ state: 'available', summary: {
                itemId, title: itemId, sound: 'notation ' + itemId, reading: 'reading ' + itemId, meaning: ['meaning ' + itemId], presentation: null
              } }))
              } });
            }
            if (request.type === 'material_eligibility') {
              if (mode === 'availability' && reads++ === 0) throw new Error('Availability unavailable');
              return JSON.stringify({ type: 'material_eligibility', items: request.items.map(item => ({
                item, availability: receipts.size ? { state: 'existing', materialId: 'saved', excluded: false } : { state: 'eligible' },
                externalStorage: receipts.size && mode === 'actions' ? [{ providerId: 'fixture.notebook', label: 'Notebook' }] : []
              })) });
            }
            if (request.type === 'capture_materials') {
              const results = request.batch.commands.map(command => {
                if (!receipts.has(command.commandId)) receipts.set(command.commandId, {
                  state: 'saved', commandId: command.commandId, materialId: 'saved-' + command.commandId,
                  committedRevision: 1, reused: false
                });
                return receipts.get(command.commandId);
              });
              return JSON.stringify({ type: 'material_captured', results });
            }
            throw new Error('Unexpected request: ' + request.type);
          }
        });
        const capture = client.captureMaterials;
        client.captureMaterials = async batch => {
          commands.push(structuredClone(batch.commands));
          const first = attempts++ === 0;
          if (first && mode === 'before') throw new Error('Rejected before commit');
          const results = await capture(batch);
          if (first && (mode === 'after' || mode === 'tiles')) throw new Error('Committed but reply rejected');
          return results;
        };
        const candidates = ['word0', 'word1'].map((phrase, index) => ({
          key: phrase, content: { ...emptyMaterial(source.packageId), phrase, itemId: phrase, packageRevision: 'package',
            source: cueAnchor(source, { index, startMs: 1500, endMs: 4000, text: phrase },
              { start: 0, end: phrase.length }, 1000) }
        }));
        window.captureState = () => ({ commands, prepared: next, committed: receipts.size, openedMaterialId });
        if (mode === 'transcript' || mode === 'vocabulary-focus' || mode === 'dictionary') {
          function SourceTranscript() {
            const [vocabulary, setVocabulary] = React.useState(mode === 'dictionary');
            // WatchScreen owns hovered words; this harness records none, so "Hovered words" empties the view.
            return <Transcript client={client} source={source} vocabulary={vocabulary} onVocabularyChange={setVocabulary} onFailing={() => {}} onRetry={() => {}} hovered={new Set()}
            open={true} onOpenChange={() => {}} onSeek={() => {}} analysis={analysis}
            onAnalysis={() => {}} onInspect={inspection => {
              window.sourceInspection = inspection;
              window.dispatchEvent(new Event('source-inspected'));
            }} />;
          }
          createRoot(document.getElementById('root')).render(<TextEnvironment.Provider value="watch"><SourceTranscript /></TextEnvironment.Provider>);
          return;
        }
        createRoot(document.getElementById('root')).render(<TextEnvironment.Provider value="reader"><CaptureList client={client}
          candidates={mode === 'actions' ? candidates.slice(0, 1) : candidates}
          presentation={mode === 'tiles' ? 'tiles' : mode === 'actions' ? 'actions' : 'rows'}
          onOpenMaterial={id => { openedMaterialId = id; }} /></TextEnvironment.Provider>);
      };
    `, resolveDir: resolve('.') , loader: 'tsx' },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
    plugins: [{
      name: 'native-presentation',
      setup(builder) {
        builder.onResolve({ filter: /material$/ }, args =>
          args.path === '../material' && args.importer.endsWith('/watch/Transcript.tsx')
            ? { path: args.path, namespace: 'capture-owner' } : undefined);
        builder.onLoad({ filter: /.*/, namespace: 'capture-owner' }, () => ({
          loader: 'ts', resolveDir: resolve('.'), contents: `
            export { cueAnchor, displayedText, emptyMaterial } from './apps/client/src/features/material/content';
            export { CaptureList, tileHelp } from './apps/client/src/features/material/CaptureList';
            export { SourceCapture } from './apps/client/src/features/material/SourceCapture';
            export { useSourcePractice } from './apps/client/src/features/material/useSourcePractice';
            export { useCandidateMeanings } from './apps/client/src/features/material/useCandidateMeanings';
          `,
        }));
        builder.onResolve({ filter: /RuntimeProvider$/ }, args => ({ path: args.path, namespace: 'presentation' }));
        builder.onResolve({ filter: /^(react-native(-unistyles)?|expo-router|@mlearn\/ui\/.*)$/ }, args =>
          args.path === '@mlearn/ui/reading-segments'
            ? { path: resolve('packages/ui/src/readingSegments.ts') }
            : args.path === '@mlearn/ui/page-context' ? { path: resolve('packages/ui/src/primitives/pageContext.ts') }
            : args.path === '@mlearn/ui/writing' ? { path: resolve('packages/ui/src/primitives/Writing.tsx') }
            : { path: args.path, namespace: 'presentation' });
        builder.onLoad({ filter: /.*/, namespace: 'presentation' }, () => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: `
            import React from 'react';
            import { initialTheme, resolveTheme } from './packages/theme/src/theme';
            export * from './packages/ui/src/primitives/Surface';
            export { writtenParts } from './packages/ui/src/primitives/writingParts';
            export const View = ({ children }) => <div>{children}</div>;
            export const Row = View;
            export const Panel = View;
            export const Platform = { OS: 'web' };
            export const AppState = { addEventListener: () => ({ remove() {} }) };
            export { levelFor } from './packages/ui/src/levelFor';
            export { isKnown, isUnknown } from './packages/ui/src/wordColor';
            export { spokenWord } from './packages/ui/src/spokenWord';
            export const useRuntime = () => ({ available: false });
            export const useWindowDimensions = () => ({ width: window.innerWidth, height: window.innerHeight });
            export const dialogSidebarBreakpoint = 720;
            export const useRouter = () => ({ push() {} });
            export const Dialog = ({ open, trigger, description, children }) => <>{trigger}{open ? <section><p data-testid="dialog-description">{description}</p>{children}</section> : null}</>;
            export const TextField = ({ label, value, onChangeText }) => <input aria-label={label} value={value} onChange={event => onChangeText(event.target.value)} />;
            export const Select = ({ label, value, options, onValueChange }) => <select aria-label={label} value={value} onChange={event => onValueChange(event.target.value)}>
              {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
            </select>;
            export const Text = ({ children, accessibilityRole }) => <span role={accessibilityRole}>{children}</span>;
            export const Button = React.forwardRef(({ label, accessibilityLabel, disabled, onPress }, ref) =>
              <button ref={ref} aria-label={accessibilityLabel ?? label} disabled={disabled} onClick={onPress}>{label}</button>);
            export const Menu = React.forwardRef(({ label, actions, disabled }, ref) => {
              const [open, setOpen] = React.useState(false);
              return <><button ref={ref} disabled={disabled} onClick={() => setOpen(value => !value)}>{label}</button>
                {open ? <div role="menu">{actions.map(action => <button key={action.id} role="menuitem"
                  onClick={() => { setOpen(false); action.onPress(); }}>{action.label}</button>)}</div> : null}</>;
            });
            export const InlineWordContent = ({ segments }) => <span>{segments.map(segment => segment.text).join('')}</span>;
            export const PronunciationReading = ({ reading }) => <span>{reading}</span>;
            export const InlineWordControl = ({ text, children, onActivate }) => <button onClick={event => {
              const node = event.currentTarget;
              onActivate({ ...node.getBoundingClientRect().toJSON(),
                measure: publish => publish(node.getBoundingClientRect()), restoreFocus: () => node.focus() });
            }}>{children ?? text}</button>;
            export const Badge = ({ label }) => <span>{label}</span>;
            export const Facts = ({ facts }) => <dl>{facts.map(fact => <dd key={fact.label}>{fact.value}</dd>)}</dl>;
            ${failureNoticeStub}
            export const StyleSheet = { create: definition => typeof definition === 'function'
              ? definition(resolveTheme(initialTheme)) : definition };
          `,
        }));
      },
    }],
  });
  const script = bundle.outputFiles[0];
  assert.ok(script);
  const browser = await chromium.launch({ headless: true });
  try {
    for (const mode of ['before', 'after', 'availability', 'tiles', 'actions', 'transcript', 'vocabulary-focus', 'dictionary'] as const) await t.test(mode, async () => {
      const page = await browser.newPage();
      page.setDefaultTimeout(3000);
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      try {
        await page.setContent('<div id="root"></div>');
        await page.addScriptTag({ content: script.text });
        await page.evaluate(mode => {
          const mount = Reflect.get(window, 'mount');
          mount(mode);
        }, mode);
        if (mode === 'dictionary') {
          await expectFailure(page, 'Dictionary entries for these words couldn’t be loaded.', null);
          await expect(page.getByTestId('dialog-description')).toHaveText('Words unavailable');
          await page.getByRole('button', { name: 'Retry source dictionary', exact: true }).click();
          await expect(page.getByRole('button', { name: 'Save word0', exact: true })).toBeVisible();
          await expect(page.getByRole('alert')).toHaveCount(0);
          return;
        }
        if (mode === 'vocabulary-focus') {
          await page.getByRole('button', { name: 'More', exact: true }).click();
          await page.getByRole('menuitem', { name: 'Vocabulary', exact: true }).click();
          const inspected = page.evaluate(() => new Promise<void>((resolve, reject) => {
            const timeout = setTimeout(() => reject(new Error('Source inspection was not published')), 3000);
            window.addEventListener('source-inspected', () => { clearTimeout(timeout); resolve(); }, { once: true });
          }));
          await page.getByRole('button', { name: 'word0', exact: true }).click();
          await inspected;
          await page.getByRole('button', { name: 'Hovered words', exact: true }).click();
          await expect(page.getByRole('button', { name: 'word0', exact: true })).toHaveCount(0);
          await page.evaluate(() => Reflect.get(window, 'sourceInspection').anchor.restoreFocus());
          await expect(page.getByRole('button', { name: 'More', exact: true })).toBeFocused();
          return;
        }
        if (mode === 'transcript') {
          await page.getByRole('button', { name: 'Save word0', exact: true }).click();
          await expect(page.getByText('Saved for review', { exact: true })).toBeVisible();
          const state = await page.evaluate(() => Reflect.get(window, 'captureState')());
          const content = state.commands[0][0].content;
          assert.equal(content.meaning, 'meaning word0');
          assert.equal(content.sound, 'reading word0');
          assert.equal(content.source.locator.positionMs, 1000);
          assert.equal(content.source.locator.selectionStart, 0);
          assert.equal(content.source.locator.selectionEnd, 5);
          return;
        }
        if (mode === 'actions') {
          await page.getByRole('button', { name: 'Save word0', exact: true }).click();
          // The capture state names the connected destination that holds the word, whichever it is.
          await expect(page.getByText('Notebook', { exact: true })).toBeVisible();
          await page.getByRole('button', { name: 'Open saved word0', exact: true }).click();
          const state = await page.evaluate(() => Reflect.get(window, 'captureState')());
          assert.equal(state.openedMaterialId, 'saved-command-0');
          assert.equal(state.prepared, 1);
          assert.equal(state.committed, 1);
          return;
        }
        if (mode === 'availability') {
          await page.getByRole('button', { name: 'Retry availability', exact: true }).click();
        }
        await page.getByRole('button', { name: 'Save all for review', exact: true }).click();
        if (mode !== 'availability') {
          await expect(page.getByRole('alert')).toHaveText('These words weren’t saved.');
          await expect(page.getByRole('button', { name: 'Retry availability', exact: true })).toHaveCount(0);
          await expect(page.getByRole('button', { name: 'Save word0', exact: true })).toHaveCount(0);
          await page.getByRole('button', { name: 'Retry failed captures (2)', exact: true }).click();
        }
        await expect(page.getByText('Saved for review', { exact: true })).toHaveCount(2);
        const state = await page.evaluate(() => Reflect.get(window, 'captureState')());
        assert.equal(state.prepared, 2);
        assert.equal(state.committed, 2);
        assert.equal(state.commands.length, mode === 'availability' ? 1 : 2);
        if (mode !== 'availability') assert.deepEqual(state.commands[1], state.commands[0]);
      } catch (cause) {
        throw new Error(`${String(cause)}\nBrowser errors: ${errors.join('\n')}\n${await page.locator('body').innerText()}`, { cause });
      } finally { await page.close(); }
    });
  } finally { await browser.close(); }
});
