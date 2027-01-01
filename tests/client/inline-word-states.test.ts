/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect } from '@playwright/test';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

const channels = (color: string) => color.startsWith('#')
  ? [...[1, 3, 5].map(at => Number.parseInt(color.slice(at, at + 2), 16)), color.length > 7 ? Number.parseInt(color.slice(7, 9), 16) / 255 : 1]
  : (([r, g, b, a = 1]) => [r, g, b, a])(color.match(/[\d.]+/g)!.map(Number));
// Browsers round a computed alpha to about two decimals.
const sameColor = (actual: string, hex: string | undefined) => hex !== undefined
  && channels(actual).every((value, index) => Math.abs(value - channels(hex)[index]) <= (index === 3 ? 0.01 : 0));
const bare = 'rgba(0, 0, 0, 0)';

test('an analyzed word, inline or in a document, shows a hover surface and stays marked while its Inspector is open, in both themes', { timeout: 60_000 }, async () => {
  // Given the real themed InlineWordControl and a panel that, like ContextPanel, holds the word's subscription while open.
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React, { useEffect, useState } from 'react';
      import { createRoot } from 'react-dom/client';
      import { flushSync } from 'react-dom';
      import { InlineWordControl } from './packages/ui/src/InlineWordControl';
      import { DocumentWord } from './packages/ui/src/Document';
      import { wordLook } from './packages/ui/src/primitives/Surface';
      import { builtInThemes, resolveTheme } from './packages/theme/src/theme';
      function Panel({ anchor, onClose }) {
        useEffect(() => anchor.subscribe?.(() => {}), [anchor]);
        return <button onClick={onClose}>Close</button>;
      }
      function App({ inDocument }) {
        const [anchor, setAnchor] = useState(null);
        return <p style={{ fontSize: 16 }}>Children {inDocument
          ? <DocumentWord text="walked" status="untracked" sourceStart={0} highlighted={false} onActivate={setAnchor}
              display={{ color: window.__theme.colors.text, knownColor: window.__theme.feedback.success,
                background: window.__theme.surfaceRoles.page.background, word: wordLook(window.__theme, 'content') }} />
          : <InlineWordControl text="walked" status="untracked" variant="body" onActivate={setAnchor} />} home.{anchor ? <Panel anchor={anchor} onClose={() => setAnchor(null)} /> : null}</p>;
      }
      const root = createRoot(document.getElementById('root'));
      window.renderWord = (id, inDocument) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<App key={id + inDocument} inDocument={inDocument} />));
      };
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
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
    for (const inDocument of [false, true]) for (const document of builtInThemes) {
      const theme = resolveTheme(document);
      await page.evaluate(`renderWord(${JSON.stringify(document.id)}, ${inDocument})`);
      const word = page.getByRole('button', { name: 'walked: untracked', exact: true });
      const fill = () => word.evaluate(element => getComputedStyle(element).backgroundColor);
      const close = page.getByRole('button', { name: 'Close', exact: true });
      await page.mouse.move(0, 200);
      assert.equal(await fill(), bare, `${document.id}: no fill at rest`);
      // When the pointer rests on the word, then it shows the word role's hover wash.
      await word.hover();
      await expect(word).not.toHaveCSS('background-color', bare);
      const hovered = await fill();
      assert.notEqual(hovered, bare, `${document.id}: hover shows a surface`);
      assert.ok(sameColor(hovered, theme.surfaceRoles.word.hover.background), `${document.id}: hover ${hovered}`);
      // When the word opens its Inspector, then it keeps the selection tint, even after the pointer leaves.
      await word.click();
      await expect(close).toBeVisible();
      await page.mouse.move(0, 200);
      await expect(word).not.toHaveCSS('background-color', hovered);
      const inspected = await fill();
      assert.ok(inspected !== bare && inspected !== hovered, `${document.id}: inspected word is marked (${inspected})`);
      assert.ok(sameColor(inspected, theme.surfaceRoles.word.selected.background), `${document.id}: inspected ${inspected}`);
      // When the Inspector closes, then the mark goes with it.
      await close.click();
      await expect(close).toBeHidden();
      await expect(word, `${document.id}: mark released`).toHaveCSS('background-color', bare);
      // When the keyboard reaches the word, then it draws the app's focus ring, never the browser outline.
      await word.focus();
      await page.keyboard.press('Shift+Tab');
      await page.keyboard.press('Tab');
      await expect(word).toBeFocused();
      await expect(word, `${document.id}: keyboard ring`).toHaveCSS('outline-style', 'solid');
      await expect(word).toHaveCSS('outline-color', `rgb(${channels(theme.colors.accent).slice(0, 3).join(', ')})`);
      // When the pointer presses the word, then it shows a pressed surface, and pointer focus draws no ring.
      await word.blur();
      const box = await word.boundingBox();
      assert.ok(box);
      await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
      await page.mouse.down();
      await expect(word, `${document.id}: pressed surface`).not.toHaveCSS('box-shadow', 'none');
      await expect(word).not.toHaveCSS('background-color', bare);
      await page.mouse.up();
      await expect(close).toBeVisible();
      await expect(word, `${document.id}: no ring after a pointer press`).toHaveCSS('outline-style', 'none');
      await close.click();
      await expect(close).toBeHidden();
    }
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
});
