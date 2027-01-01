/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { failureNoticeStub } from './failure-notice-stub';

test('the evidence says what happened, who judged it and what the state rests on', { timeout: 30000 }, async () => {
    const bundle = await build({
        stdin: { contents: `
            import React from 'react';
            import { createRoot } from 'react-dom/client';
            import { KnowledgeEvidence } from './apps/client/src/features/inspector/KnowledgeEvidence';
            const event = { environment: 'review', imported: false, undone: false, corrected: false, now: false };
            const answered = { kind: 'answered', got: 'right', judge: 'self', helped: false, worked: false, response: null };
            const page = { link: 'target>form', state: 'inferred_known', next: null, items: [
                { ...event, id: 'tap', t: 5, environment: 'reader', undone: true, what: { kind: 'said', said: 'unknown' } },
                { ...event, id: 'typed', t: 4, now: true, corrected: true,
                    what: { ...answered, judge: 'check', response: "didn't fold" } },
                { ...event, id: 'helped', t: 3, what: { ...answered, got: 'wrong', helped: true } },
                { ...event, id: 'given', t: 2, what: { kind: 'given' } },
                { ...event, id: 'anki', t: 1, imported: true, what: { ...answered, judge: 'outside', worked: true } },
            ] };
            const client = { evidence: async () => page };
            createRoot(document.getElementById('root')).render(<KnowledgeEvidence client={client}
                link={page.link} label="Formation" onBack={() => {}} />);
        `, resolveDir: resolve('.'), loader: 'tsx' },
        bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
        define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_PUBLIC_MLEARN_METRICS': '"0"' },
        plugins: [{
            name: 'native-presentation',
            setup(builder) {
                builder.onResolve({ filter: /^(react-native|react-native-unistyles|@mlearn\/ui\/(badge|button|layout|failure-notice|text))$/ },
                    args => ({ path: args.path, namespace: 'presentation' }));
                builder.onLoad({ filter: /.*/, namespace: 'presentation' }, () => ({
                    loader: 'tsx', resolveDir: resolve('.'), contents: `
                        import React from 'react';
                        export const View = React.forwardRef(({ children, testID }, ref) =>
                            <div ref={ref} tabIndex={-1} data-testid={testID}>{children}</div>);
                        export const Row = View;
                        ${failureNoticeStub}
                        export const Text = ({ children, accessibilityRole }) => <span role={accessibilityRole}>{children}</span>;
                        export const Badge = ({ label }) => <span data-testid="badge">{label}</span>;
                        export const Button = React.forwardRef(({ label, accessibilityLabel, onPress }, ref) =>
                            <button ref={ref} aria-label={accessibilityLabel} onClick={onPress}>{label}</button>);
                        export const StyleSheet = { create: definition => definition({
                            spacing: { small: 8, compact: 4 }, media: { border: '#505050' }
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
        const page = await browser.newPage();
        page.setDefaultTimeout(3000);
        const errors: string[] = [];
        page.on('pageerror', error => errors.push(error.message));
        await page.setContent('<div id="root"></div>');
        await page.addScriptTag({ content: script.text });
        const entry = (id: string) => page.getByTestId(`evidence-${id}`);
        // Every event says what happened, who judged it and whether it counts.
        await expect(page.getByTestId('knowledge-now')).toHaveText(/^Now\s*Known\?$/);
        await expect(entry('typed').getByText("“didn't fold”", { exact: true })).toBeVisible();
        await expect(entry('typed').getByTestId('badge')).toHaveText(['Correct']);
        await expect(entry('typed')).toContainText('Checked · Corrected · The state comes from this');
        await expect(entry('tap')).toContainText('You said Unknown');
        await expect(entry('tap')).toContainText('Undone, doesn’t count');
        await expect(entry('helped')).toContainText('Rated by you · With help');
        await expect(entry('helped').getByTestId('badge')).toHaveText(['Incorrect']);
        await expect(entry('given')).toContainText('It was shown before you answered');
        await expect(entry('anki')).toContainText('Imported');
        await expect(entry('anki')).toContainText('From another app · Worked out');
        await expect(page.getByText('The state comes from this')).toHaveCount(1);
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});
