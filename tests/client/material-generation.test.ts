/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { failureNoticeStub } from './failure-notice-stub';

// The real generation controls with portable controls, router and runtime client replaced at their boundaries.
function bundleGenerationControls() {
  return build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { RuntimeError } from '@mlearn/runtime-client';
      import { MaterialGenerationControls } from './apps/client/src/features/material/MaterialGenerationControls';
      window.admissions = 0;
      const client = {
        materialGenerations: async () => ({ items: [], next: null }),
        prepareMaterialGeneration: (basis, instruction, maximum) => ({ commandId: 'generation-1', basis, instruction, maximum }),
        generateMaterial: async () => {
          window.admissions += 1;
          throw new RuntimeError({ kind: 'unreachable', service: 'provider', why: 'silent' }, 'No provider endpoint is configured');
        },
      };
      const basis = { kind: 'material', material: { id: 'material-1', revision: 1 } };
      createRoot(document.getElementById('root')).render(<MaterialGenerationControls client={client} open basis={basis}
        onProposal={() => {}} onCollected={() => {}} />);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'generation-host',
      setup(builder) {
        builder.onResolve({ filter: /^react-native$|^react-native-unistyles$|^expo-router$|^@mlearn\/ui\// },
          args => ({ path: args.path, namespace: 'generation-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'generation-host' }, args => {
          const common = `import React from 'react';`;
          let contents: string;
          switch (args.path) {
            case 'react-native':
              contents = `${common} export const View = ({ children, testID }) => <div data-testid={testID}>{children}</div>;`; break;
            case 'react-native-unistyles':
              contents = `export const StyleSheet = { create: () => ({ stack: {} }) };`; break;
            case 'expo-router':
              contents = `window.navigations = [];
                const router = { push: to => window.navigations.push(to) };
                export const useRouter = () => router;`; break;
            default:
              contents = `${common}
                export const Row = ({ children }) => <div>{children}</div>;
                export const Text = ({ children }) => <span>{children}</span>;
                export const Button = ({ label, accessibilityLabel, disabled, onPress }) =>
                  <button aria-label={accessibilityLabel ?? label} disabled={disabled} onClick={onPress}>{label}</button>;
                export const TextField = ({ label, value, onChangeText }) =>
                  <input aria-label={label} value={value} onChange={e => onChangeText(e.target.value)} />;
                export const Select = ({ label, options, value, onValueChange }) =>
                  <select aria-label={label} value={value} onChange={e => onValueChange(e.target.value)}>
                    {options.map(option => <option key={option.value} value={option.value}>{option.label}</option>)}
                  </select>;
                ${failureNoticeStub}
              `;
          }
          return { contents, loader: 'tsx', resolveDir: resolve('.') };
        });
      },
    }],
  });
}

test('generating with no usable AI provider names the missing provider, routes to its setup and leaves Generate available',
  { timeout: 30_000 }, async () => {
    const bundle = await bundleGenerationControls();
    assert.ok(bundle.outputFiles[0]);
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.setContent('<div id="root"></div>');
      await page.addScriptTag({ content: bundle.outputFiles[0].text });
      await page.getByRole('button', { name: 'Proposal generation and saved jobs', exact: true }).click();
      const generate = page.getByRole('button', { name: 'Generate text proposals', exact: true });

      // When the runtime refuses admission because no provider can run it.
      await generate.click();

      // Then the state is named with its one recovery, and no phantom job is left to cancel or recover.
      await expect(page.getByRole('alert')).toHaveText('No AI provider is set up.');
      await expect(generate).toBeEnabled();
      await expect(page.getByRole('button', { name: 'Cancel proposal generation' })).toHaveCount(0);
      await expect(page.getByRole('button', { name: 'Recover generation action' })).toHaveCount(0);
      await page.getByRole('button', { name: 'Set up AI provider', exact: true }).click();
      assert.deepEqual(await page.evaluate('window.navigations'), [{ pathname: '/settings', params: { section: 'ai' } }]);
      assert.equal(await page.evaluate('window.admissions'), 1);
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  });
