/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { expectFailure, failureNoticeStub } from './failure-notice-stub';

test('Inspector graph navigation keeps source identity separate from active targets', { timeout: 30000 }, async t => {
  // Inspector and React execute unchanged. The graph callback and presentation
  // seams isolate navigation from graph paging, native rendering and storage.
  const bundle = await build({
    stdin: { contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { flushSync } from 'react-dom';
      import { Inspector } from './apps/client/src/features/inspector/Inspector';
      const revision = 'a'.repeat(64);
      const source = {
        sourceId: 'source', contentRevision: 'content', packageId: 'package',
        packageVersion: '1', text: 'original context',
        locator: { kind: 'document', resourceId: 'document', position: 0,
          selectionStart: 0, selectionEnd: 8 }
      };
      const anchor = {
        x: 10, y: 20, width: 30, height: 40,
        measure: publish => publish({ x: 10, y: 20, width: 30, height: 40 }),
        restoreFocus() {}
      };
      window.originalAnchor = anchor;
      window.mount = scenario => {
        window.relatedScenario = scenario === 'knowledge';
        const initial = { inferred: 'inferred_known', inferredUnknown: 'inferred_unknown',
          failedClaim: 'untracked', closedDuringClaim: 'untracked' }[scenario] ?? 'known';
        const calls = [], claims = [];
        let releaseSlow, pendingSlow, failure = true, command = 0;
        const stateOf = itemId => {
          const said = claims.filter(tap => tap.met.item === itemId).at(-1)?.said;
          return said ? (said === 'withdraw' ? 'untracked' : said) : itemId === 'alternative' ? initial : 'untracked';
        };
        // How words of three languages are shown, and what their packages say about how they sound.
        const heard = {
          german: { shown: [['text', 'Tisch'], ['sound', 'tɪʃ']], sounds: { shown: 'tɪʃ', reading: null, spoken: 'Tisch' } },
          japanese: { shown: [['text', '机'], ['sound', 'つくえ']], sounds: { shown: 'つくえ', reading: 'つくえ', spoken: 'つくえ' } },
          signed: { shown: [['hands', 'WAVE']], sounds: { shown: null, reading: null, spoken: null } },
        }[scenario];
        const lookup = item => ({
          // An answer makes a word known too, but only what the learner said stands here.
          said: stateOf(item).includes('known') && !stateOf(item).startsWith('inferred') && (scenario !== 'knownByAnswer' || claims.length)
            ? [item + '-meaning>meaning'] : [],
          meant: Array.from({ length: scenario === 'senses' ? 2 : 1 }, () => ({ written: item + '-written>text', meaning: item + '-meaning>meaning' })),
          sounds: heard?.sounds ?? { shown: null, reading: null, spoken: 'headword ' + item },
          packageId: 'package', packageVersion: '1', packageRevision: revision,
          item: { item, label: 'word', shown: heard ? heard.shown.map(([ch, v]) => ({ ch, v })) : [{ ch: 'text', v: 'headword ' + item }],
            links: ['written', 'meaning'].map(kind => ({ link: item + '-' + kind, kind, ends: {} })),
            // The ability that colours words is deliberately not the first one of the item.
            main: { written: item + '-written>text', meaning: item + '-meaning>meaning' },
            senses: scenario === 'senses' ? [
              { dot: 'sense:one', heading: '', labels: ['adverb'], texts: ['that is to say'], examples: [], notes: [], language: 'en', from: null },
              { dot: 'sense:two', heading: '', labels: ['conjunction'], texts: ['in other words'], examples: [], notes: [], language: 'en', from: null }]
              : [{ dot: 'sense:one', heading: '', labels: [], texts: ['meaning ' + item], examples: [], notes: [], language: 'en', from: null }],
            attribution: 'fixture' },
          states: stateOf(item) === 'untracked' ? [] : [{ link: item + '-meaning>meaning', state: stateOf(item) }]
        });
        const client = {
          lookUp: met => {
            calls.push(met);
            const itemId = met.item;
            if (itemId === 'slow') {
              pendingSlow = new Promise(resolve => { releaseSlow = resolve; });
              return pendingSlow;
            }
            if (itemId === 'failed' && failure) {
              failure = false;
              return Promise.reject(new Error('lookup failed'));
            }
            return Promise.resolve(lookup(itemId));
          },
          describeLanguage: async () => ({ language: 'fixture', label: 'Fixture', attribution: 'Fixture',
            channels: [], kinds: [], situations: [],
            abilities: [{ id: 'meaning', label: 'Meaning', kind: 'meaning', end: 'meaning' },
              { id: 'written', label: 'Written recognition', kind: 'written', end: 'text' }] }),
          prepareTap: (met, link, said, from) => ({ commandId: 'claim-' + command++, met, link, said, ...from }),
          // A held claim stays in flight until the test releases it, as a slow native write would.
          tap: change => window.failClaim
            ? (window.failClaim = false, Promise.reject(new Error('claim refused')))
            : window.holdClaim
            ? new Promise(resolve => { window.releaseClaim = () => { claims.push(change); resolve(lookup(change.met.item)); }; })
            : (claims.push(change), Promise.resolve(lookup(change.met.item))),
          // The state of the related word is the newest one when the page is read.
          related: async ({ met }) => ({ center: lookup(met.item), next: null,
            related: [{ ...lookup('near'), states: [{ link: 'near-meaning>meaning', state: stateOf(met.item) }] }],
            bridges: [{ label: 'Shares a meaning', from: met.item + '-meaning>meaning', to: 'near-meaning>meaning' }] })
        };
        window.navigationState = () => ({ calls, claims });
        window.releaseSlow = async () => {
          releaseSlow(lookup('slow'));
          await pendingSlow;
          await Promise.resolve();
          flushSync(() => {});
        };
        function Fixture() {
          const [changed, setChanged] = React.useState(false);
          const inspection = React.useMemo(() => ({
            sourceForm: changed ? 'replacement phrase' : 'original phrase',
            context: changed ? 'replacement context' : 'original context',
            words: [{ item: 'root', seen: [], link: null }, { item: 'alternative', seen: ['met form'], hints: ['its own'], link: null }],
            initialItemId: 'alternative',
            sourceAnchor: changed ? { ...source, sourceId: 'replacement' } : source,
            openedAt: () => ({ environment: 'watch', thing: { place: [0, 8], candidates: [], scaffolds: ['meaning_beside'] } }),
            anchor, packageRevision: revision
          }), [changed]);
          return <><button onClick={() => setChanged(true)}>Replace source</button>
            <Inspector inspection={inspection} packageId="package" client={client}
              onChanged={async () => { window.sourceRefreshes = (window.sourceRefreshes ?? 0) + 1; }} onClose={() => {}} /></>;
        }
        createRoot(document.getElementById('root')).render(<Fixture />);
      };
    `, resolveDir: resolve('.'), loader: 'tsx' },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
    plugins: [{
      name: 'inspector-presentation',
      setup(builder) {
        const inspectorFile = /\/inspector\/\w+\.tsx$/;
        builder.onResolve({ filter: /^\.\/RelatedDetails$/ }, args =>
          args.importer.endsWith('/inspector/Inspector.tsx')
            ? { path: args.path, namespace: 'graph' } : undefined);
        builder.onLoad({ filter: /.*/, namespace: 'graph' }, () => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: `
            import { RelatedDetails as RealRelatedDetails } from './apps/client/src/features/inspector/RelatedDetails';
            export function RelatedDetails({ itemId, onInspectTarget, ...props }) {
              if (window.relatedScenario)
                return <RealRelatedDetails itemId={itemId} onInspectTarget={onInspectTarget} {...props} />;
              return <section data-testid="graph-target" data-target={itemId}>
                {['deep', 'slow', 'failed', itemId + '-next'].map(id =>
                  <button key={id} onClick={() => onInspectTarget(id)}>Graph: {id}</button>)}
              </section>;
            }
          `,
        }));
        builder.onResolve({ filter: /^(\.\.\/(material|linguistic|explanation)|\.\/KnowledgeEvidence|\.\.\/\.\.\/bootstrap\/RuntimeProvider)$/ }, args =>
          inspectorFile.test(args.importer)
            ? { path: args.path, namespace: 'features' } : undefined);
        builder.onLoad({ filter: /.*/, namespace: 'features' }, () => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: `
            export { emptyMaterial } from './apps/client/src/features/material/content';
            export const useRuntime = () => ({ available: false });
            export const Pronunciation = ({ reading }) => <output data-testid="sounding">{reading}</output>, WritingNotice = () => null;
            export const LanguageScope = ({ children }) => children;
            export const useLanguageLook = () => ({ coloring: null, writing: null, language: null });
            export const MaterialEditor = () => null, UnavailableSave = () => null, SavedPanel = () => null, samePlace = () => false;
            export * from './apps/client/src/features/linguistic/meaning';
            export const ExampleSentence = ({ example }) => <p>{example.text}</p>;
            export const CaptureList = ({ candidates, renderMenu, leading }) =>
              <><output data-testid="capture-content">{JSON.stringify(candidates[0].content)}</output>{leading}{renderMenu?.([])}</>;
            export const useExplanation = () => ({ open: false, isOpen: () => false });
            export const ExplanationPanel = () => null;
            export const SourceActions = ({ source, menuActions = [] }) => <>
              <output data-testid="source-actions">{JSON.stringify(source)}</output>
              {menuActions.map(action => <button key={action.id} disabled={action.disabled} onClick={action.onPress}>{action.label}</button>)}
            </>;
            export const KnowledgeEvidence = ({ link, onBack }) =>
              <section><output data-testid="evidence-link">{link}</output>
                <button onClick={onBack}>Back to entry</button></section>;
          `,
        }));
        builder.onResolve({ filter: /^\.\/PronunciationPlayback$/ }, () => ({ path: 'voice', namespace: 'voice' }));
        builder.onLoad({ filter: /.*/, namespace: 'voice' }, () => ({ loader: 'tsx', resolveDir: resolve('.'), contents: `
          export const PronunciationPlayback = ({ text }) => <output data-testid="voice">{text}</output>;` }));
        builder.onResolve({ filter: /^\.\.\/learner$/ }, () => ({ path: 'learner', namespace: 'learner' }));
        builder.onLoad({ filter: /.*/, namespace: 'learner' }, () => ({ contents: `
          export const useLearnerRead = () => ({ value: null, gettingReady: true, problem: null, retry() {} });
          export const chanceLine = () => '';` }));
        builder.onResolve({ filter: /^@mlearn\/ui\/writing$/ }, () => ({ path: resolve('packages/ui/src/primitives/Writing.tsx') }));
        builder.onResolve({ filter: /^(react-native(-unistyles)?|expo-router|@mlearn\/ui\/.*)$/ }, args =>
          ({ path: args.path, namespace: 'presentation' }));
        builder.onLoad({ filter: /.*/, namespace: 'presentation' }, () => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: `
            import React from 'react';
            import { initialTheme, resolveTheme } from './packages/theme/src/theme';
            export * from './packages/ui/src/primitives/Surface';
            export const View = React.forwardRef(({ children, testID }, ref) => <div ref={ref} data-testid={testID}>{children}</div>);
            export const Platform = { OS: 'web' };
            export const useWindowDimensions = () => ({ width: window.innerWidth, height: window.innerHeight, scale: 1, fontScale: 1 });
            export const Row = View;
            ${failureNoticeStub}
            export const Text = ({ children, accessibilityRole }) => <span role={accessibilityRole}>{children}</span>;
            export const Explained = ({ name, children }) => <span title={name}>{children}</span>;
            export const Badge = ({ label }) => <span>{label}</span>;
            export const BulletList = ({ items }) => <ul>{items.map(item => <li key={item}>{item}</li>)}</ul>;
            export const Button = React.forwardRef(({ label, accessibilityLabel, accessibilityState, disabled, onPress }, ref) =>
              <button ref={ref} aria-label={accessibilityLabel ?? label}
                aria-expanded={accessibilityState?.expanded} aria-pressed={accessibilityState?.selected} disabled={disabled} onClick={onPress}>{label}</button>);
            export const Menu = Button;
            export const ContextPanel = ({ title, anchor, sourceContext, headerAction, footer, popover, children, onClose }) =>
              <section data-testid="panel" data-original-anchor={anchor === window.originalAnchor}>
                <h1>{title}</h1><button onClick={onClose}>Close Inspector</button><output data-testid="context">{sourceContext}</output>
                {headerAction}{children}<footer>{footer}</footer>{popover}
              </section>;
            export const Dialog = ({ trigger }) => trigger;
            export const useRouter = () => ({ push() {} });
            export const StyleSheet = { create: definition => definition(resolveTheme(initialTheme)) };
          `,
        }));
      },
    }],
  });
  const script = bundle.outputFiles[0];
  assert.ok(script);
  const browser = await chromium.launch({ headless: true });
  try {
    for (const [scenario, spoken, shown, kept] of [['german', 'Tisch', 'tɪʃ', ''], ['japanese', 'つくえ', 'つくえ', 'つくえ'], ['signed', null, '', '']] as const) {
      await t.test(`${scenario} is read aloud as its package allows`, async () => {
        const page = await browser.newPage();
        page.setDefaultTimeout(3000);
        try {
          await page.setContent('<div id="root"></div>');
          await page.addScriptTag({ content: script.text });
          await page.evaluate(scenario => Reflect.get(window, 'mount')(scenario), scenario);
          await expect(page.getByTestId('sounding')).toHaveText(shown);
          assert.deepEqual(await page.getByTestId('voice').allInnerTexts(), spoken === null ? [] : [spoken]);
          // What is saved with the word is what Review reads aloud later.
          assert.equal(JSON.parse(await page.getByTestId('capture-content').innerText()).sound, kept);
        } finally { await page.close(); }
      });
    }
    for (const scenario of ['identity', 'stale', 'bounded', 'replacement', 'knowledge', 'inferred', 'inferredUnknown', 'alreadyKnown', 'knownByAnswer', 'closedDuringClaim', 'failedClaim', 'senses'] as const) {
      await t.test(scenario, async () => {
        const page = await browser.newPage();
        page.setDefaultTimeout(3000);
        try {
          // Given: a source-selected dictionary alternative with its own claim.
          await page.setContent('<div id="root"></div>');
          await page.addScriptTag({ content: script.text });
          await page.evaluate(scenario => Reflect.get(window, 'mount')(scenario), scenario);
          await expect(page.getByRole('heading')).toHaveText('headword alternative');
          if (scenario === 'identity') {
            await expect(page.getByRole('button', { name: 'Inspect', exact: true })).toHaveAttribute('aria-expanded', 'false');
            await expect(page.getByText('In text: original phrase', { exact: true })).toBeVisible();
          }
          if (scenario === 'senses') {
            // Senses and their part of speech sit under the gloss at rest; Inspect is only for relationships and provenance.
            await expect(page.getByRole('button', { name: 'Inspect', exact: true })).toHaveAttribute('aria-expanded', 'false');
            await expect(page.getByText('adverb', { exact: true })).toBeVisible();
            await expect(page.getByRole('button', { name: 'Sense 2: in other words', exact: true })).toBeVisible();
            await expect(page.getByRole('button', { name: 'Related', exact: true })).toHaveCount(0);
          }
          if (scenario === 'failedClaim') {
            // When the footer's Known claim fails while the claim controls are closed,
            await page.evaluate(() => Reflect.set(window, 'failClaim', true));
            await page.getByRole('button', { name: 'Known', exact: true }).click();
            // then the failure and its retry show beside the footer, and Retry saves the same claim.
            await expectFailure(page, 'Your knowledge change wasn’t saved.', null);
            await page.getByRole('button', { name: 'Save again', exact: true }).click();
            await expect(page.getByTestId('knowledge-state')).toHaveText('Known');
            await expect(page.getByRole('alert')).toHaveCount(0);
            const { claims } = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.deepEqual(claims.map((tap: { said: string; commandId: string }) => [tap.said, tap.commandId]), [['known', 'claim-0']]);
            return;
          }
          await page.getByRole('button', { name: 'Inspect', exact: true }).click();
          await page.getByRole('button', { name: 'Related', exact: true }).click();

          if (scenario === 'knowledge') {
            // When a tap is saved, the related words are read again without a manual refresh.
            const near = page.getByTestId('related-item');
            await expect(near).toContainText('headword near');
            await expect(near.getByText('Known', { exact: true })).toBeVisible();
            await page.getByRole('button', { name: 'Adjust knowledge', exact: true }).click();
            await page.getByRole('button', { name: 'Mark Meaning as unknown', exact: true }).click();
            await expect(page.getByTestId('knowledge-state')).toHaveText(['Unknown', 'Unknown']);
            // Then they agree, while source identity and the active target remain unchanged.
            await expect(near.getByText('Unknown', { exact: true })).toBeVisible();
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
            assert.equal(JSON.parse(await page.getByTestId('capture-content').innerText()).itemId, 'alternative');
            await expect(page.getByTestId('context')).toHaveText('original context');
          } else if (scenario === 'inferred' || scenario === 'inferredUnknown') {
            // Then the inference is labelled with a question mark, apart from the Known action, which stays an action:
            // pressing it asserts Known whatever was inferred, and the label then reads plain "Known".
            const state = page.getByTestId('knowledge-state');
            await expect(state).toHaveText(scenario === 'inferred' ? 'Known?' : 'Unknown?');
            await page.getByRole('button', { name: 'Known', exact: true }).click();
            await expect(state).toHaveText('Known');
            const { claims } = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.deepEqual(claims, [{ commandId: 'claim-0', said: 'known', link: 'alternative-meaning>meaning',
              met: { packageId: 'package', expectedRevision: 'a'.repeat(64), item: 'alternative', seen: ['met form'], hints: ['its own'] },
              environment: 'watch', thing: { place: [0, 8], candidates: [], scaffolds: ['meaning_beside'] },
              cue: [{ ch: 'text', v: 'original phrase' }] }]);
          } else if (scenario === 'closedDuringClaim') {
            // When the learner presses Known and closes the Inspector before the claim is saved (M05-7),
            await page.evaluate(() => Reflect.set(window, 'holdClaim', true));
            await page.getByRole('button', { name: 'Known', exact: true }).click();
            await page.getByRole('button', { name: 'Close Inspector', exact: true }).click();
            await page.evaluate(() => Reflect.get(window, 'releaseClaim')());
            // then the saved claim still reaches the source, which refreshes its annotations once.
            await expect.poll(() => page.evaluate(() => Reflect.get(window, 'sourceRefreshes'))).toBe(1);
            const { claims } = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.deepEqual(claims.map((tap: { said: string }) => tap.said), ['known']);
          } else if (scenario === 'alreadyKnown') {
            // Then a word the learner already called known, by a tap or in Review, reads plain "Known", and the action
            // beside it, which looks as it always does, takes that back with one press.
            const state = page.getByTestId('knowledge-state');
            await expect(state).toHaveText('Known');
            await page.getByRole('button', { name: 'Known', exact: true }).click();
            await expect(state).toHaveCount(0);
            await expect(page.getByRole('button', { name: 'Known', exact: true })).toBeEnabled();
            const { claims } = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.deepEqual(claims.map((tap: { link: string; said: string }) => [tap.link, tap.said]),
              [['alternative-meaning>meaning', 'withdraw']]);
          } else if (scenario === 'knownByAnswer') {
            // Then there is nothing to take back: Known says it, and only then can it be taken back.
            const known = page.getByRole('button', { name: 'Known', exact: true });
            await expect(page.getByTestId('knowledge-state')).toHaveText('Known');
            await expect(known).toHaveAttribute('aria-pressed', 'false');
            await page.getByRole('button', { name: 'Adjust knowledge', exact: true }).click();
            await expect(page.getByRole('button', { name: 'Withdraw what you said about Meaning', exact: true })).toBeDisabled();
            await expect(page.getByRole('button', { name: 'Mark Meaning as known', exact: true })).toHaveAttribute('aria-pressed', 'false');
            await page.getByRole('button', { name: 'Close Knowledge', exact: true }).click();
            await known.click();
            await expect(known).toHaveAttribute('aria-pressed', 'true');
            await known.click();
            await expect(page.getByTestId('knowledge-state')).toHaveCount(0);
            const { claims } = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.deepEqual(claims.map((tap: { said: string }) => tap.said), ['known', 'withdraw']);
          } else if (scenario === 'identity') {
            // When: a related target is inspected and claimed.
            await page.getByRole('button', { name: 'Graph: deep', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword deep');
            // An untracked word shows no state: the only "Known" on the panel
            // is the Known action, which states nothing about the word.
            await expect(page.getByTestId('knowledge-state')).toHaveCount(0);
            await expect(page.getByText(/^(Known|Unknown)\??$/)).toHaveCount(1);
            await expect(page.getByRole('button', { name: 'Known', exact: true })).toHaveText('Known');
            await page.getByRole('button', { name: 'Adjust knowledge', exact: true }).click();
            await page.getByRole('button', { name: 'Mark Meaning as known', exact: true }).click();
            await expect(page.getByRole('button', { name: 'Show history', exact: true })).toBeEnabled();
            await page.getByRole('button', { name: 'Show history', exact: true }).click();

            // Then: claim/evidence/capture use that identity, never root Knowledge
            // or the original inflected phrase, while source provenance is intact.
            const state = await page.evaluate(() => Reflect.get(window, 'navigationState')());
            assert.equal(state.claims[0].met.item, 'deep');
            assert.equal(state.claims[0].link, 'deep-meaning>meaning');
            assert.ok(state.calls.every((call: { packageId: string; expectedRevision: string }) =>
              call.packageId === 'package' && call.expectedRevision === 'a'.repeat(64)));
            await expect(page.getByTestId('evidence-link')).toHaveText('deep-meaning>meaning');
            const content = JSON.parse(await page.getByTestId('capture-content').innerText());
            assert.equal(content.itemId, 'deep');
            assert.equal(content.phrase, 'headword deep');
            assert.equal(content.context, 'original context');
            assert.equal(content.source.sourceId, 'source');
            assert.deepEqual(JSON.parse(await page.getByTestId('source-actions').innerText()), content.source);
            await expect(page.getByTestId('panel')).toHaveAttribute('data-original-anchor', 'true');
            await expect(page.getByTestId('context')).toHaveText('original context');
            await page.getByRole('button', { name: 'Back to original phrase', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
            await expect(page.getByRole('button', { name: 'Related', exact: true })).toBeFocused();
            const root = JSON.parse(await page.getByTestId('capture-content').innerText());
            assert.equal(root.itemId, 'alternative');
            assert.equal(root.phrase, 'original phrase');
            // The other entry is listed under its own name, and opens in place.
            await page.getByRole('button', { name: 'Dictionary alternatives (1)', exact: true }).click();
            await page.getByRole('button', { name: 'headword root · meaning root', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword root');
            await expect(page.getByRole('button', { name: 'Dictionary alternatives (1)', exact: true })).toBeFocused();
            assert.equal(JSON.parse(await page.getByTestId('capture-content').innerText()).itemId, 'root');
          } else if (scenario === 'stale') {
            // When: Return abandons a pending lookup, then that lookup completes.
            await page.getByRole('button', { name: 'Graph: slow', exact: true }).click();
            await page.getByRole('button', { name: 'Back to original phrase', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
            await page.evaluate(() => Reflect.get(window, 'releaseSlow')());
            // Then: stale completion cannot replace the root or its Material.
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
            assert.equal(JSON.parse(await page.getByTestId('capture-content').innerText()).itemId, 'alternative');
            await page.getByRole('button', { name: 'Graph: failed', exact: true }).click();
            await expectFailure(page, 'This entry couldn’t be looked up.', null);
            await page.getByRole('button', { name: 'Retry lookup', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword failed');
          } else if (scenario === 'bounded') {
            // When: traversal exceeds the retained history bound.
            let target = 'alternative';
            for (let index = 0; index < 18; index++) {
              target += '-next';
              await page.getByRole('button', { name: 'Graph: ' + target, exact: true }).click();
              await expect(page.getByRole('heading')).toHaveText('headword ' + target);
            }
            for (let index = 0; index < 15; index++) {
              await page.getByRole('button', { name: 'Back', exact: true }).click();
              target = target.slice(0, -5);
              await expect(page.getByRole('heading')).toHaveText('headword ' + target);
            }
            // Then: only sixteen deep targets remain, but root Return survives.
            await expect(page.getByRole('button', { name: 'Back', exact: true })).toHaveCount(0);
            await page.getByRole('button', { name: 'Back to original phrase', exact: true }).click();
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
          } else {
            // When: the original source changes while a deep lookup is pending.
            await page.getByRole('button', { name: 'Graph: slow', exact: true }).click();
            await page.getByRole('button', { name: 'Replace source', exact: true }).click();
            await expect(page.getByTestId('context')).toHaveText('replacement context');
            await expect(page.getByRole('heading')).toHaveText('headword alternative');
            await page.evaluate(() => Reflect.get(window, 'releaseSlow')());
            // Then: source lifetime reset drops history and late publication.
            await expect(page.getByRole('button', { name: 'Back to original phrase', exact: true })).toHaveCount(0);
            const content = JSON.parse(await page.getByTestId('capture-content').innerText());
            assert.equal(content.itemId, 'alternative');
            assert.equal(content.phrase, 'replacement phrase');
            assert.equal(content.source.sourceId, 'replacement');
          }
        } finally { await page.close(); }
      });
    }
  } finally { await browser.close(); }
});
