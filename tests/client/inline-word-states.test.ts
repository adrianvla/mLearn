/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

const cssColor = (hex: string) => {
  const [r, g, b] = [1, 3, 5].map(at => Number.parseInt(hex.slice(at, at + 2), 16));
  const alpha = hex.length > 7 ? Number.parseInt(hex.slice(7, 9), 16) / 255 : 1;
  return alpha === 1 ? `rgb(${r}, ${g}, ${b})` : `rgba(${r}, ${g}, ${b}, ${Number(alpha.toFixed(3))})`;
};
const sameColor = (actual: string, expected: string) =>
  actual.replace(/(\.\d{3})\d+/g, '$1') === expected;

test('an analyzed word shows a hover surface and stays marked while its Inspector is open, in both themes', { timeout: 60_000 }, async () => {
  // Given the real themed InlineWord and a panel that, like ContextPanel, holds the word's subscription while open.
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React, { useEffect, useState } from 'react';
      import { createRoot } from 'react-dom/client';
      import { flushSync } from 'react-dom';
      import { InlineWord } from './packages/ui/src/InlineWord';
      import { builtInThemes, resolveTheme } from './packages/theme/src/theme';
      function Panel({ anchor, onClose }) {
        useEffect(() => anchor.subscribe?.(() => {}), [anchor]);
        return <button onClick={onClose}>Close</button>;
      }
      function App() {
        const [anchor, setAnchor] = useState(null);
        return <p style={{ fontSize: 16 }}>Children <InlineWord text="walked" status="untracked" variant="body"
          onActivate={setAnchor} /> home.{anchor ? <Panel anchor={anchor} onClose={() => setAnchor(null)} /> : null}</p>;
      }
      const root = createRoot(document.getElementById('root'));
      window.renderWord = id => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<App key={id} />));
      };
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic',
    alias: { 'react-native': 'react-native-web' },
    resolveExtensions: ['.web.tsx', '.web.ts', '.tsx', '.ts', '.web.js', '.js', '.mjs', '.json'],
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_OS': '"web"', __DEV__: 'false', global: 'window' },
    plugins: [{
      name: 'word-host',
      setup(builder) {
        builder.onResolve({ filter: /^react-native-unistyles$|^react-native-svg$/ }, args => ({ path: args.path, namespace: 'word-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'word-host' }, args => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: args.path === 'react-native-unistyles' ? `
            export const StyleSheet = { create: factory => new Proxy({}, { get: (_, key) => factory(window.__theme)[key] }) };
            export const useUnistyles = () => ({ theme: window.__theme });
          ` : `
            export default () => null;
            export const Path = () => null, Defs = Path, LinearGradient = Path, Stop = Path;
          `,
        }));
      },
    }],
  });
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 480, height: 240 } });
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    for (const document of builtInThemes) {
      const theme = resolveTheme(document);
      await page.evaluate(`renderWord(${JSON.stringify(document.id)})`);
      const word = page.getByRole('button', { name: 'walked: untracked', exact: true });
      const fill = () => word.evaluate(element => getComputedStyle(element).backgroundColor);
      const close = page.getByRole('button', { name: 'Close', exact: true });
      await page.mouse.move(0, 200);
      assert.equal(await fill(), 'rgba(0, 0, 0, 0)', `${document.id}: no fill at rest`);
      // When the pointer rests on the word, then it shows the word role's hover wash.
      await word.hover();
      assert.ok(sameColor(await fill(), cssColor(theme.surfaceRoles.word.hover.background)), `${document.id}: hover ${await fill()}`);
      // When the word opens its Inspector, then it keeps the selection tint, even after the pointer leaves.
      await word.click();
      await expect(close).toBeVisible();
      await page.mouse.move(0, 200);
      assert.ok(sameColor(await fill(), cssColor(theme.surfaceRoles.word.selected.background)), `${document.id}: inspected ${await fill()}`);
      // When the Inspector closes, then the mark goes with it.
      await close.click();
      await expect(close).toBeHidden();
      assert.equal(await fill(), 'rgba(0, 0, 0, 0)', `${document.id}: mark released`);
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
});
