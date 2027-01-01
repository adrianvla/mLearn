/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';

// The real owner of the languages on the screen, with a runtime whose descriptions wait until the test answers them.
function bundleLanguageScope() {
  return build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { LanguageScope, forgetLanguages } from './apps/client/src/features/linguistic/languageScope';
      import { useWritingTag } from '@mlearn/ui/writing';
      window.packagesChanged = forgetLanguages;
      const Shown = () => <output>{useWritingTag(true) ?? 'nothing claimed'}</output>;
      createRoot(document.getElementById('root')).render(<LanguageScope packageId="example.south"><Shown /></LanguageScope>);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'language-host',
      setup(builder) {
        builder.onResolve({ filter: /^react-native$|^@mlearn\/ui\/text$|RuntimeProvider$/ }, args => ({ path: args.path, namespace: 'language-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'language-host' }, args => ({ loader: 'tsx', resolveDir: resolve('.'),
          contents: args.path === 'react-native' ? `export const Platform = { OS: 'web' };`
            : args.path === '@mlearn/ui/text' ? `export const Text = ({ children }) => <p role="note">{children}</p>;`
            : `window.answers = [];
              const client = {
                snapshot: async () => ({ installedPackages: [{ id: 'example.south' }] }),
                describeLanguage: () => new Promise(answer => { window.answers.push(writing => answer({ writing })); }),
              };
              const host = { available: true, client };
              export const useRuntime = () => host;` }));
      },
    }],
  });
}

test('a package change while a language is first read asks for it again, and the dropped answer changes nothing', { timeout: 30_000 }, async () => {
  const bundle = await bundleLanguageScope();
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    const asked = () => page.evaluate<number>('window.answers.length');
    await expect.poll(asked).toBe(1);
    await page.evaluate('window.packagesChanged()');
    await expect.poll(asked).toBe(2);
    await page.evaluate('window.answers[0]("zh-Hans")');
    await expect(page.locator('output')).toHaveText('nothing claimed');
    await page.evaluate('window.answers[1]("zh-Hant")');
    await expect(page.locator('output')).toHaveText('zh-Hant');
  } finally { await browser.close(); }
});
