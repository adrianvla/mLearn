/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { failureNoticeStub } from './failure-notice-stub';

test('a checked capture and a self-rating read differently in Knowledge evidence', { timeout: 30000 }, async () => {
    // Given one validated capture and one self-rated recall for the same capability.
    const bundle = await build({
        stdin: { contents: `
            import React from 'react';
            import { createRoot } from 'react-dom/client';
            import { KnowledgeEvidence } from './apps/client/src/features/inspector/KnowledgeEvidence';
            const observation = (sequence, capture) => ({
                sequence, attemptId: 'attempt-' + sequence, sessionId: 'session', encounterId: 'encounter-' + sequence,
                active: true, createdAt: 1700000000 + sequence, packageVersion: '1.0.0', packageRevision: 'revision',
                probeId: 'probe', probeContractVersion: 1, direction: 'focused',
                conditions: { revealed: true, exposureCount: 1, assistance: [], delivery: 'text' },
                grade: { targetId: 'answer', quality: 'fluent', method: 'remembered', easy: false },
                assessed: true, practice: false, purpose: 'calibration', source: null, targetId: 'target',
                ...(capture ? { capture } : {}),
            });
            const page = {
                projection: { key: { packageId: 'package', targetId: 'target', capability: 'form' },
                    claim: null, assessed: true, prediction: null, revision: 1, status: 'assessed_known' },
                claimRevision: null, assessedAttempt: 'attempt-2', next: null,
                observations: [
                    observation(2, { id: 'capture', response: { kind: 'typed_text', text: "didn't fold" },
                        conditions: { revealed: false, exposureCount: 1, assistance: [], delivery: 'text' },
                        feedback: { contractVersion: 1, taskId: 'task', taskRevision: 3, validatorId: 'validator',
                            outcomes: [{ targetId: 'answer', result: 'accepted', reason: 'finite_match' }] } }),
                    observation(1, null),
                ],
            };
            const client = { knowledgeEvidence: async () => page };
            createRoot(document.getElementById('root')).render(<KnowledgeEvidence client={client}
                knowledgeKey={page.projection.key} label="Formation" onBack={() => {}} />);
        `, resolveDir: resolve('.'), loader: 'tsx' },
        bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic',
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
        // When the learner reads the evidence list.
        const checked = page.getByTestId('knowledge-observation-attempt-2');
        const rated = page.getByTestId('knowledge-observation-attempt-1');
        // Then the capture shows the learner's response and the validator's verdict, and the self-rating says so.
        await expect(checked.getByText("“didn't fold”", { exact: true })).toBeVisible();
        await expect(checked.getByTestId('badge')).toHaveText(['Correct']);
        await expect(checked.getByText(/Self-rated/)).toHaveCount(0);
        await expect(rated.getByText(/^Self-rated/)).toBeVisible();
        await expect(rated.getByTestId('badge')).toHaveCount(0);
        // And the validator's provenance sits behind the attempt's details.
        await checked.getByRole('button', { name: 'Attempt 2 details', exact: true }).click();
        await expect(checked.getByText(/Validator: validator · task task · revision 3/)).toBeVisible();
        await expect(checked.getByText(/finite_match/)).toBeVisible();
        assert.deepEqual(errors, []);
    } finally { await browser.close(); }
});
