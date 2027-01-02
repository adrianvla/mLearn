/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import type { Item, RelatedPage, KnownItem } from '@mlearn/contracts';
import { expectFailure, failureNoticeStub } from './failure-notice-stub';

const packageId = 'example.language';
const revision = 'a'.repeat(64);
const looked = (name: string, extra: Partial<Item> = {}, states: KnownItem['states'] = []): KnownItem => ({
    packageId, packageVersion: '1', packageRevision: revision, states, said: [], meant: (extra.senses ?? []).map(() => ({})), sounds: { shown: null, reading: null, spoken: null },
    item: { item: `item:${name}`, label: 'Package kind', shown: [{ ch: 'text', v: name }], attribution: 'Item source',
        links: ['meaning', 'sound'].map(kind => ({ link: `${name}/${kind}`, kind, ends: {} })), main: {}, ...extra },
});
const root = looked('Root', { facts: [{ label: 'Strokes', values: ['16', '17'], attribution: 'Fact source' }] });
const bound = looked('Bound', { senses: [{ dot: 'sense:one', heading: '', labels: [], texts: ['Ordinary gloss'], examples: [], notes: [], language: 'en', from: null }] },
    [{ link: 'Bound/sound>sound', state: 'inferred_known' }]);
const plain = looked('Plain');
const first: RelatedPage = {
    center: root, related: [bound, plain], next: 'item:Plain',
    bridges: [
        { label: 'Shares a meaning', from: 'Root/meaning>sense', to: 'Bound/meaning>sense' },
        { label: 'Sounds the same', from: 'Root/sound>sound', to: 'Bound/sound>sound' },
        { label: 'Sounds the same', from: 'Root/sound>sound', to: 'Plain/sound>sound' },
    ],
};
const last: RelatedPage = { ...first, related: [], bridges: [], next: null };

test('related items show why they are there, their own state, and recover', { timeout: 30000 }, async t => {
    // Given real React and the typed runtime client; only native presentation is
    // substituted, following the adjacent client browser harness conventions.
    const bundle = await build({
        stdin: { contents: `
            import React from 'react';
            import { createRoot } from 'react-dom/client';
            import { flushSync } from 'react-dom';
            import { RelatedDetails } from './apps/client/src/features/inspector/RelatedDetails';
            import { createBoundedReadTestClient } from './packages/runtime-client/tests/boundedReadFixture';
            const first = ${JSON.stringify(first)}, last = ${JSON.stringify(last)};
            const root = createRoot(document.getElementById('root'));
            window.mount = mode => {
                let attempts = 0, release;
                const queries = [], inspected = [], cancelled = [];
                const client = createBoundedReadTestClient({ commandId: () => 'unused', execute: async raw => {
                    const { query } = JSON.parse(raw); queries.push(query);
                    const attempt = ++attempts;
                    if ((mode === 'held' || mode === 'stopped' || mode === 'revision') && attempt === 1)
                        await new Promise(resolve => { release = resolve; });
                    if ((mode === 'retry' && attempt === 1) || (mode === 'continuation' && attempt === 2))
                        return JSON.stringify({ type: 'error', failure: { kind: 'bug', number: 7 } });
                    const template = query.after || mode === 'stopped' && attempt > 1 ? last : first;
                    const { packageId, item, expectedRevision } = query.met;
                    const page = item === 'replacement' || expectedRevision !== first.center.packageRevision
                        ? { ...last, center: { ...last.center, packageId, packageRevision: expectedRevision,
                            item: { ...last.center.item, item, facts: [{ label: 'Fact', values: ['Replacement'], attribution: 'x' }] } } }
                        : template;
                    return JSON.stringify({ type: 'related', page });
                } });
                const read = client.related;
                const receipts = [];
                client.related = (query, signal) => {
                    signal?.addEventListener('abort', () => cancelled.push(query), { once: true });
                    const receipt = read(query, signal);
                    receipts.push(receipt.then(() => {}, () => {}));
                    return receipt;
                };
                const render = props => flushSync(() => root.render(<RelatedDetails client={client}
                    packageId={first.center.packageId} itemId={first.center.item.item}
                    packageRevision={first.center.packageRevision} onInspectTarget={id => inspected.push(id)} {...props} />));
                window.related = { queries, inspected, cancelled, release: () => { release?.(); return Promise.all(receipts); }, render,
                    unmount: () => flushSync(() => root.render(null)) };
                render({});
            };
        `, resolveDir: resolve('.'), loader: 'tsx' },
        bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
        define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
        plugins: [{
            name: 'native-presentation',
            setup(builder) {
                builder.onResolve({ filter: /^(react-native|react-native-unistyles|@mlearn\/ui\/(badge|button|failure-notice|layout|text))$/ },
                    args => ({ path: args.path, namespace: 'presentation' }));
                builder.onResolve({ filter: /^\.\.\/linguistic$/ }, () => ({ path: resolve('apps/client/src/features/linguistic/meaning.ts') }));
                builder.onLoad({ filter: /.*/, namespace: 'presentation' }, () => ({
                    loader: 'tsx', resolveDir: resolve('.'), contents: `
                        import React from 'react';
                        export const View = ({ children, testID }) => <div data-testid={testID}>{children}</div>;
                        export const Row = View;
                        ${failureNoticeStub}
                        export const Badge = ({ label }) => <span>{label}</span>;
                        export const Text = ({ children, accessibilityRole }) => <span role={accessibilityRole}>{children}</span>;
                        export const Button = ({ label, accessibilityLabel, disabled, onPress }) =>
                            <button aria-label={accessibilityLabel ?? label} disabled={disabled} onClick={onPress}>{label}</button>;
                        export const StyleSheet = { create: definition => definition({
                            spacing: { small: 8 }, media: { border: '#505050' }
                        }) };
                    `,
                }));
            },
        }],
    });
    const script = bundle.outputFiles[0];
    assert.ok(script);
    const browser = await chromium.launch({ headless: true });
    try {
        for (const mode of ['semantics', 'retry', 'continuation', 'held', 'revision', 'stopped'] as const)
            await t.test(mode, async () => {
                const page = await browser.newPage();
                page.setDefaultTimeout(3000);
                const errors: string[] = [];
                page.on('pageerror', error => errors.push(error.message));
                try {
                    await page.setContent('<div id="root"></div>');
                    await page.addScriptTag({ content: script.text });
                    await page.evaluate(mode => Reflect.get(window, 'mount')(mode), mode);
                    if (mode === 'held' || mode === 'revision') {
                        // When replacing scope before releasing an old receipt,
                        // then only the replacement may remain visible.
                        await page.evaluate(mode => Reflect.get(window, 'related').render(mode === 'held'
                            ? { itemId: 'replacement' } : { packageRevision: 'c'.repeat(64) }), mode);
                        assert.equal(await page.evaluate(() => Reflect.get(window, 'related').cancelled.length), 1);
                        await expect(page.getByTestId('related-details')).toContainText('Replacement');
                        await page.evaluate(() => Reflect.get(window, 'related').release());
                        await expect(page.getByTestId('related-item')).toHaveCount(0);
                    } else if (mode === 'stopped') {
                        // When stopping and explicitly refreshing a held read,
                        // its old transport receipt must not restore the old page.
                        await page.getByRole('button', { name: 'Stop', exact: true }).click();
                        assert.equal(await page.evaluate(() => Reflect.get(window, 'related').cancelled.length), 1);
                        await page.getByRole('button', { name: 'Refresh', exact: true }).click();
                        await expect(page.getByTestId('related-item')).toHaveCount(0);
                        await expect(page.getByRole('button', { name: 'Stop', exact: true })).toHaveCount(0);
                        await page.evaluate(() => Reflect.get(window, 'related').release());
                        await expect(page.getByTestId('related-item')).toHaveCount(0);
                    } else {
                        if (mode === 'retry') {
                            await expectFailure(page, 'Related words couldn’t be loaded.', 'Failure 7.');
                            await page.getByRole('button', { name: 'Retry related words', exact: true }).click();
                        }
                        await expect(page.getByTestId('related-item')).toHaveCount(3);
                        if (mode === 'semantics') {
                            const related = page.getByTestId('related-details');
                            await expect(related).toContainText('Strokes: 16, 17');
                            await expect(related).not.toContainText('Fact source');
                            await expect(page.getByText('Bound/meaning', { exact: false })).toHaveCount(0);
                            await page.getByRole('button', { name: 'Sources', exact: true }).click();
                            await expect(related).toContainText('Fact source');
                            await expect(related).toContainText('Item source');
                            await page.getByRole('button', { name: 'Sources', exact: true }).click();
                            await expect(related).not.toContainText('Item source');
                            // One item is near in two ways; its state belongs to the way it was heard.
                            const reasons = page.getByTestId('related-reason');
                            await expect(reasons).toHaveCount(2);
                            await expect(reasons.nth(0)).toContainText('Shares a meaning');
                            await expect(reasons.nth(0)).toContainText('Ordinary gloss');
                            await expect(reasons.nth(0)).not.toContainText('Known?');
                            await expect(reasons.nth(1).getByTestId('related-item').nth(0)).toContainText('Known?');
                            await expect(reasons.nth(1).getByTestId('related-item').nth(1)).not.toContainText('Known');
                            await page.getByRole('button', { name: 'Inspect Bound', exact: true }).first().click();
                            assert.deepEqual(await page.evaluate(() => Reflect.get(window, 'related').inspected), ['item:Bound']);
                        }
                        // When continuing, the next native page replaces this page.
                        await page.getByRole('button', { name: 'More', exact: true }).click();
                        if (mode === 'continuation') {
                            await expectFailure(page, 'Related words couldn’t be loaded.', 'Failure 7.');
                            await expect(page.getByTestId('related-item')).toHaveCount(3);
                            await page.getByRole('button', { name: 'Retry related words', exact: true }).click();
                        }
                        await expect(page.getByTestId('related-item')).toHaveCount(0);
                        await expect(page.getByRole('button', { name: 'More', exact: true })).toHaveCount(0);
                        const queries = await page.evaluate(() => Reflect.get(window, 'related').queries);
                        assert.deepEqual(queries.at(-1), {
                            met: { packageId, item: root.item.item, expectedRevision: revision, seen: [] }, after: first.next,
                        });
                    }
                    assert.deepEqual(errors, []);
                } finally { await page.close(); }
            });
    } finally { await browser.close(); }
});
