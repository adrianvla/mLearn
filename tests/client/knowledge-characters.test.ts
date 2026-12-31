/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import type { CollectionItemId, CollectionQuery } from '@mlearn/contracts';
import { expectFailure, failureNoticeStub } from './failure-notice-stub';

const PRACTICE_CHOICE = 'Practice';
const PRACTICE_START = 'Practise selected';

// The real screen with portable controls/runtime replaced at their boundaries.
// Opaque package kind and target IDs deliberately carry no language code,
// character suffix or dictionary prefix.
function bundleKnowledgeScreen() {
    return build({
      stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
        import React from 'react';
        import { createRoot } from 'react-dom/client';
        import { KnowledgeScreen } from './apps/client/src/features/knowledge/KnowledgeScreen';
        createRoot(document.getElementById('root')).render(<KnowledgeScreen />);
      ` },
      bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic',
      define: { 'process.env.NODE_ENV': '"production"' },
      plugins: [{
        name: 'knowledge-host',
        setup(builder) {
          builder.onResolve({ filter: /^@mlearn\/ui\/writing$/ }, () => ({ path: resolve('packages/ui/src/primitives/Writing.tsx') }));
          builder.onResolve({ filter: /^react-native$|^react-native-unistyles$|^expo-router$|^@mlearn\/ui\/|RuntimeProvider$|^\.\.\/(inspector|linguistic|collection|learner)$/ },
            args => ({ path: args.path, namespace: 'knowledge-host' }));
          builder.onLoad({ filter: /.*/, namespace: 'knowledge-host' }, args => {
            const common = `import React from 'react';`;
            let contents: string;
            switch (args.path) {
              case 'react-native':
                contents = `${common}
                  export const Platform = { OS: 'web' };
                  export const AccessibilityInfo = {};
                  export const AppState = { addEventListener: () => ({ remove() {} }) };
                  export const findNodeHandle = () => null;
                  export const useWindowDimensions = () => ({ width: 1440, height: 900 });
                  export const View = React.forwardRef(({ children, testID }, ref) =>
                    <div ref={ref} data-testid={testID}>{children}</div>);
                  export const Image = ({ accessibilityLabel }) => <img alt={accessibilityLabel} />;
                `; break;
              case 'react-native-unistyles':
                contents = `import { initialTheme, resolveTheme } from './packages/theme/src/theme';
                  export const StyleSheet = { create: fn => fn(resolveTheme(initialTheme)) };`; break;
              case '@mlearn/ui/surface':
                contents = `export * from './packages/ui/src/primitives/Surface';`; break;
              case 'expo-router':
                contents = `${common}
                  export const useFocusEffect = callback => React.useEffect(callback, [callback]);
                  export const useLocalSearchParams = () => ({});
                  const router = { push() {}, replace() {} };
                  export const useRouter = () => router;
                `; break;
              case '../../bootstrap/RuntimeProvider':
                contents = `
                  import { RuntimeError } from '@mlearn/runtime-client';
                  const kinds = [
                    { id: 'unit-v9', label: 'Script units', color: null, attribution: 'Fixture' },
                    { id: 'entry-v4', label: 'Lexical entries', color: null, attribution: 'Fixture' },
                  ];
                  const capability = { id: 'decode-v3', label: 'Decode' };
                  // A package capability no fixture target supports.
                  const unsupported = { id: 'listen-v2', label: 'Listen' };
                  const description = { language: 'fixture', label: 'Fixture', channels: [], kinds: [], situations: [],
                    abilities: [capability, unsupported].map(value => ({ ...value, kind: value.id, end: 'meaning' })),
                    attribution: 'Fixture', catalog: { kinds, capabilities: [capability], scopes: [], levels: [] } };
                  const row = (id, title, kind, supported) => ({
                    kind: 'target', target: { kind, summary: {
                      targetId: id, title, sound: null, reading: null, summary: id,
                      presentation: null,
                    }, main: supported ? { [capability.id]: id + '>meaning' } : {}, scopes: [], levels: [], extensions: {} },
                    knowledge: supported ? [{ link: id + '>meaning', state: 'known' }] : [],
                    materialCount: 0,
                  });
                  const rows = [
                    row('opaque-a', '木', 'unit-v9', true),
                    row('opaque-b', '𠮷', 'unit-v9', false),
                    row('opaque-c', '語', 'unit-v9', true),
                    row('opaque-d', 'word', 'entry-v4', true),
                  ];
                  window.requests = [];
                  window.reviews = [];
                  function kindOf(filter) {
                    if (filter.kind === 'entity_kind') return filter.id;
                    if (filter.kind === 'all') return filter.filters.map(kindOf).find(Boolean);
                    return null;
                  }
                  const client = {
                    prepareMeeting: meeting => meeting,
                    meet: async meeting => { (window.meetings ??= []).push(meeting); },
                    snapshot: async () => ({ installedPlugins: [
                      { id: 'fixture.pkg', displayName: 'Fixture', capabilities: ['read'] },
                    ] }),
                    currentCollectionPreparation: async () => null,
                    describeLanguage: async () => description,
                    prepareReviewStart: mode => ({ commandId: 'practice-' + window.reviews.length, mode }),
                    review: async command => {
                      window.reviews.push(command);
                      throw new RuntimeError('invalid_review', 'Canonical Practice omitted a requested capability');
                    },
                    collection: async query => {
                      window.requests.push(query);
                      if (window.holdNextCollection) {
                        window.holdNextCollection = false;
                        await new Promise((resolve, reject) => {
                          window.rejectHeldCollection = () => reject(new Error('Collection fixture unavailable'));
                          window.signalCollectionEntered();
                        });
                      }
                      const kind = kindOf(query.filter);
                      const matches = rows.filter(row => !kind || row.target.kind === kind);
                      return { state: 'ready', page: {
                        items: query.after ? matches.slice(2) : matches.slice(0, 2),
                        count: matches.length, next: query.after || matches.length <= 2 ? null : 'opaque-cursor', previous: null,
                        packageRevision: 'revision-pinned', knowledgeRevision: 1, materialRevision: 1,
                      } };
                    },
                  };
                  const host = { available: true, client };
                  export const useRuntime = () => host;
                `; break;
              case '../collection':
                contents = `${common}
                  export function useCollectionSelection(client, query, items) {
                    const [enabled, setEnabled] = React.useState(false);
                    const [ids, setIds] = React.useState([]);
                    window.selectionInput = { query, items };
                    return { enabled, setEnabled, count: ids.length, canToggle: true, blocked: false,
                      selection: ids.length ? { id: 'selection-1', targetCount: ids.length, materialCount: 0 } : null,
                      selected: item => ids.includes(item.targetId),
                      toggle: item => setIds(old => old.includes(item.targetId)
                        ? old.filter(id => id !== item.targetId) : [...old, item.targetId]),
                    };
                  }
                  export const CollectionSelectionControls = ({ state }) => <>
                    <button aria-label="Selection" onClick={() => state.setEnabled(!state.enabled)}>Selection</button>
                    <output data-testid="selected-count">{state.count}</output>
                  </>;
                  export const useCollectionBulkActions = () => ({});
                  export const CollectionSelectionToggle = ({ state }) =>
                    <button aria-label="Selection" onClick={() => state.setEnabled(!state.enabled)}>Selection</button>;
                  export const CollectionSelectionBar = ({ state, children }) => <div>
                    <output data-testid="selected-count">{state.count}</output>{children}
                  </div>;
                  export const CollectionSelectionStatus = () => null;
                  export const CollectionFilters = ({ onApply }) =>
                    <button aria-label="Fixture compound filter" onClick={() =>
                      onApply({ kind: 'any', filters: [{ kind: 'material', state: 'saved' }, { kind: 'source', sourceId: 'source-7' }] })
                    }>Filter</button>;
                `; break;
              case '../linguistic':
                contents = `export { languageName, languageOption } from './apps/client/src/features/linguistic/languageName';
                export { openingLanguage } from './apps/client/src/features/linguistic/openingLanguage';
                ${common}
                  export const LanguageScope = ({ children }) => <>{children}</>;
                  export const WritingNotice = () => null;
                  export const useLanguageLook = () => ({ coloring: null, writing: null });
                  export { meaningLine } from './apps/client/src/features/linguistic/meaning';
                  export const LinguisticWord = ({ text, activation }) =>
                    <button data-status={activation.status} onClick={event => {
                      const target = event.currentTarget;
                      activation.onActivate({ x: 0, y: 0, width: 44, height: 44,
                        measure: () => {}, restoreFocus: () => target.focus() });
                    }}>{text}</button>;
                `; break;
              case '../learner':
                contents = `export const useLearnerRead = () => ({ value: null, gettingReady: true, problem: null, retry() {} });
                  export const learningChange = () => null;
                  export const learningLines = () => [];`; break;
              case '../inspector':
                contents = `${common}
                  export { knowledgeState } from './apps/client/src/features/inspector/knowledgeState';
                  export const Inspector = ({ inspection, packageId, onClose }) =>
                    <section data-testid="inspector" data-package={packageId}
                      data-target={inspection.words[0].item} data-revision={inspection.packageRevision}
                      data-source={JSON.stringify(inspection.sourceAnchor)}>
                      <button aria-label="Close inspection" onClick={() => {
                        inspection.anchor.restoreFocus(); onClose();
                      }}>Close</button>
                    </section>;
                `; break;
              case '@mlearn/ui/brand':
                contents = `export const logoSource = { uri: 'fixture-logo' };`; break;
              default:
                contents = `${common}
                  export const AppShell = ({ header, children }) => <main>{header}{children}</main>;
                  export const useFormFactor = () => 'desktop';
                  export const ControlCapsule = ({ label, children }) => <div role="toolbar" aria-label={label}>{children}</div>;
                  export const CapsuleDivider = () => null;
                  export const Row = ({ children }) => <div>{children}</div>;
                  export const Text = React.forwardRef(({ children, tabIndex }, ref) =>
                    <span ref={ref} tabIndex={tabIndex}>{children}</span>);
                  export const Button = ({ label, accessibilityLabel, accessibilityState, disabled, onPress }) =>
                    <button aria-label={accessibilityLabel ?? label} aria-pressed={accessibilityState?.selected}
                      disabled={disabled} onClick={onPress}>{label}</button>;
                  export const Trend = () => null;
                  export const Proportions = ({ parts, testID }) => <div data-testid={testID}>{parts.map(part => part.label + ' ' + part.count).join(' ')}</div>;
                  export const SegmentedControl = ({ value, options, onValueChange }) =>
                    <div>{options.map(option => <button key={option.value}
                      aria-pressed={value === option.value} onClick={() => onValueChange(option.value)}>
                      {option.label}</button>)}</div>;
                  export const Menu = React.forwardRef(({ label, actions, disabled }, ref) => {
                    const [open, setOpen] = React.useState(false);
                    return <><button ref={ref} disabled={disabled} aria-haspopup="menu"
                      aria-expanded={open} onClick={() => setOpen(value => !value)}>{label}</button>
                      {open ? <div role="menu">{actions.map(action => <button key={action.id} role="menuitem"
                        aria-label={action.current ? action.label + ', current' : action.label}
                        disabled={action.disabled}
                        onClick={() => { setOpen(false); action.onPress(); }}>{action.label}</button>)}</div> : null}</>;
                  });
                  export const Select = ({ label, options, value, onValueChange }) =>
                    <select aria-label={label} value={value} onChange={e => onValueChange(e.target.value)}>
                      {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
                    </select>;
                  export const TextField = ({ label, value, onChangeText }) =>
                    <input aria-label={label} value={value} onChange={e => onChangeText(e.target.value)} />;
                  export const Badge = ({ label }) => <span>{label}</span>;
                  ${failureNoticeStub}
                `;
            }
            return { contents, loader: 'tsx', resolveDir: resolve('.') };
          });
        },
      }],
    });
}

test('package kind scopes both bounded pages and selection while grid/list retain target inspection identity',
  { timeout: 30_000 }, async () => {
    const bundle = await bundleKnowledgeScreen();
    assert.ok(bundle.outputFiles[0]);
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.setContent('<div id="root"></div>');
      await page.addScriptTag({ content: bundle.outputFiles[0].text });
      await expect(page.getByTestId('knowledge-target-opaque-a')).toBeVisible();

      // When selecting the package-declared kind, both the server request and
      // frozen-selection query must include it alongside the existing filter.
      await page.getByRole('button', { name: 'Fixture compound filter' }).click();
      await page.getByLabel('Knowledge entity kind').selectOption('unit-v9');
      await expect(page.getByLabel('Knowledge entity kind')).toHaveValue('unit-v9');
      await expect(page.getByTestId('knowledge-target-opaque-b')).toBeVisible();
      const scoped = await page.evaluate<{
        request: CollectionQuery;
        selection: { query: CollectionQuery; items: CollectionItemId[] };
      }>(`({
        request: window.requests.at(-1), selection: window.selectionInput,
      })`);
      assert.deepEqual(scoped.request.filter, {
        kind: 'all', filters: [
          { kind: 'text', text: '' },
          { kind: 'any', filters: [{ kind: 'material', state: 'saved' }, { kind: 'source', sourceId: 'source-7' }] },
          { kind: 'entity_kind', id: 'unit-v9' },
        ],
      });
      assert.deepEqual(scoped.selection.query, { ...scoped.request, after: null });
      assert.deepEqual(scoped.selection.items, [
        { kind: 'target', targetId: 'opaque-a' }, { kind: 'target', targetId: 'opaque-b' },
      ]);

      // When switching layout, selection and the bounded data page are retained.
      await page.getByRole('button', { name: 'Selection', exact: true }).click();
      await page.getByRole('button', { name: 'Select 木', exact: true }).click();
      const reads = await page.evaluate('window.requests.length');
      await page.getByLabel('Knowledge layout').selectOption('grid');
      await expect(page.getByRole('button', { name: 'Select 木', exact: true })).toHaveAttribute('aria-pressed', 'true');
      await expect(page.getByTestId('selected-count')).toHaveText('1');
      await expect(page.getByTestId('knowledge-target-opaque-a').getByText('opaque-a', { exact: true })).toHaveCount(0);
      assert.equal(await page.evaluate('window.requests.length'), reads);
      assert.equal(await page.getByTestId('knowledge-target-opaque-c').count(), 0);

      // Then metadata-only entries remain inspectable, with no invented state,
      // rewritten target, source anchor or capability promoted from the package.
      const metadata = page.getByRole('button', { name: '𠮷', exact: true });
      await expect(metadata).toHaveAttribute('data-status', 'unavailable');
      await metadata.click();
      const inspector = page.getByTestId('inspector');
      await expect(inspector).toHaveAttribute('data-target', 'opaque-b');
      await expect(inspector).toHaveAttribute('data-package', 'fixture.pkg');
      await expect(inspector).toHaveAttribute('data-revision', 'revision-pinned');
      await expect(inspector).toHaveAttribute('data-source', 'null');
      // Opening it is recorded as one look-up, without a text it was in.
      assert.deepEqual(await page.evaluate('window.meetings.map(({ environment, things, acts }) => [environment, things.map(thing => thing.candidates[0].item), acts])'),
        [['knowledge', ['opaque-b'], [{ open: { ms: 0, entry: 0 } }]]]);
      await page.getByRole('button', { name: 'Close inspection' }).click();
      await expect(metadata).toBeFocused();
      await page.getByLabel('Knowledge layout').selectOption('list');
      await expect(page.getByTestId('selected-count')).toHaveText('1');
      await expect(page.getByTestId('knowledge-target-opaque-a').getByText('opaque-a', { exact: true })).toBeVisible();

      // Native cursors are used unchanged, and changing kind returns to page one
      // rather than locally filtering the previous page or reusing its cursor.
      await page.getByRole('button', { name: 'Next page', exact: true }).click();
      await expect(page.getByTestId('knowledge-target-opaque-c')).toBeVisible();
      assert.equal(await page.evaluate('window.requests.at(-1).after'), 'opaque-cursor');
      await page.getByLabel('Knowledge entity kind').selectOption('entry-v4');
      await expect(page.getByTestId('knowledge-target-opaque-d')).toBeVisible();
      assert.equal(await page.evaluate('window.requests.at(-1).after'), null);
      assert.equal(await page.getByTestId('knowledge-target-opaque-c').count(), 0);
      assert.deepEqual(errors, []);

      // When a kind-scoped request is held and then fails, metadata controls
      // must remain focused and usable rather than disappearing with the rows.
      await page.evaluate(`window.holdNextCollection = true;
        window.collectionEntered = new Promise(resolve => { window.signalCollectionEntered = resolve; });
        void 0;`);
      await page.getByLabel('Knowledge entity kind').focus();
      await page.getByLabel('Knowledge entity kind').selectOption('unit-v9');
      await page.evaluate('window.collectionEntered');
      try {
        await expect(page.getByLabel('Knowledge entity kind')).toBeVisible();
        await expect(page.getByLabel('Knowledge entity kind')).toBeFocused();
      } finally {
        await page.evaluate('window.rejectHeldCollection()');
      }
      await expectFailure(page, 'Your Knowledge list couldn’t be loaded.', 'Collection fixture unavailable');
      await page.getByLabel('Knowledge entity kind').selectOption('');
      await expect(page.getByTestId('knowledge-target-opaque-a')).toBeVisible();
      await expect(page.getByLabel('Knowledge entity kind')).toHaveValue('');
    } finally {
      await browser.close();
    }
  });

test('selecting an entry keeps the list in place', { timeout: 30_000 }, async () => {
  const bundle = await bundleKnowledgeScreen();
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    await page.getByRole('button', { name: 'Selection', exact: true }).click();
    const row = page.getByTestId('knowledge-target-opaque-b');
    await expect(row).toBeVisible();
    const before = (await row.boundingBox())?.y;
    // When the first entry is selected, nothing is inserted above the list.
    await page.getByRole('button', { name: 'Select 木', exact: true }).click();
    await expect(page.getByTestId('selected-count')).toHaveText('1');
    assert.equal((await row.boundingBox())?.y, before);
  } finally {
    await browser.close();
  }
});

test('selected Practice offers only what the selected targets support, and a rejected choice can be changed',
  { timeout: 30_000 }, async () => {
    const bundle = await bundleKnowledgeScreen();
    assert.ok(bundle.outputFiles[0]);
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.setContent('<div id="root"></div>');
      await page.addScriptTag({ content: bundle.outputFiles[0].text });
      await page.getByRole('button', { name: 'Selection', exact: true }).click();
      await page.getByRole('button', { name: 'Select 木', exact: true }).click();

      // Given a selected target that supports only one package capability, the
      // Practice choice must not offer the capability it cannot be practised in.
      const choice = page.getByLabel(PRACTICE_CHOICE, { exact: true });
      await expect(choice).toBeEnabled();
      const offered = await choice.locator('option').evaluateAll(options =>
        options.map(option => (option as HTMLOptionElement).value).filter(Boolean));
      assert.deepEqual(offered, ['decode-v3']);

      // When the runtime still rejects the choice, the failure names a way on:
      // no Retry resends the rejected command and the choice stays changeable.
      await choice.selectOption('decode-v3');
      await page.getByRole('button', { name: PRACTICE_START, exact: true }).click();
      await expect(page.getByText('These items can’t be practised this way. Choose something else to practise.')).toBeVisible();
      await expect(page.getByRole('button', { name: /Retry/ })).toHaveCount(0);
      await expect(choice).toBeEnabled();
      assert.equal(await page.evaluate('window.reviews.length'), 1);
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  });
