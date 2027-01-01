/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, expect, type Page } from '@playwright/test';
import { pill } from '../../packages/ui/src/primitives/Surface';
import { contrast, parseHex } from '../../packages/ui/src/primitives/Contrast';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

/** Each label's ink against every rendered pixel of its pill's middle band, inks hidden for one screenshot:
 * gradients and the page showing through are measured as drawn. */
async function lowestContrasts(page: Page) {
  const labels = await page.evaluate(() => [...document.querySelectorAll('span')].filter(node => /^#[0-9A-F]{6}$/.test(node.textContent ?? ''))
    .map(node => {
      const ink = getComputedStyle(node).color.match(/\d+/g)!.map(Number);
      const { x, y, width, height } = node.parentElement!.getBoundingClientRect();
      node.style.color = 'transparent';
      return { label: node.textContent!, ink, box: { x: x + scrollX, y: y + scrollY, width, height } };
    }));
  const png = (await page.screenshot({ fullPage: true })).toString('base64');
  const lowest = await page.evaluate(async ({ source, items }) => {
    const weights = [0.2126, 0.7152, 0.0722];
    const image = new Image();
    image.src = `data:image/png;base64,${source}`;
    await image.decode();
    const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
    const context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0);
    return items.map(({ ink, box }) => {
      const { data } = context.getImageData(Math.round(box.x + box.width / 4), Math.round(box.y + 2),
        Math.round(box.width / 2), Math.round(box.height - 4));
      let inkLuminance = 0;
      for (let channel = 0; channel < 3; channel += 1) {
        const value = ink[channel] / 255;
        inkLuminance += weights[channel] * (value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
      }
      let worst = Infinity;
      for (let at = 0; at < data.length; at += 4) {
        let pixelLuminance = 0;
        for (let channel = 0; channel < 3; channel += 1) {
          const value = data[at + channel] / 255;
          pixelLuminance += weights[channel] * (value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4);
        }
        worst = Math.min(worst, (Math.max(inkLuminance, pixelLuminance) + 0.05) / (Math.min(inkLuminance, pixelLuminance) + 0.05));
      }
      return worst;
    });
  }, { source: png, items: labels.map(({ ink, box }) => ({ ink, box })) });
  return labels.map((item, index) => ({ label: item.label, lowest: lowest[index] }));
}

test('package-colored labels remain readable on content and media surfaces in both themes', { timeout: 60_000 }, async () => {
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { Badge } from './packages/ui/src/Badge';
      import { GroundContext } from './packages/ui/src/primitives/Ground';
      import { builtInThemes, resolveTheme } from './packages/theme/src/theme';
      import { ThemeFixture } from 'react-native-unistyles';
      const colors = ['#FF44CC', '#FF0000', '#0000FF', '#00FF00', '#FFFF00', '#000000', '#FFFFFF'];
      createRoot(document.getElementById('root')).render(<>
        {builtInThemes.map(document => {
          const theme = resolveTheme(document);
          return <ThemeFixture key={document.id} value={theme}>
            {[['content', theme.colors.surface], ['media', '#212121'], ['media', '#FFFFFF'], ['content', '#000000']].map(([ground, page]) =>
              <section key={ground + page} style={{padding:12,background:page}}><GroundContext.Provider value={ground}>
                {colors.map(color => <Badge key={color} label={color} color={color} variant="label" />)}
              </GroundContext.Provider></section>)}
          </ThemeFixture>;
        })}
      </>);
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
    define: { 'process.env.NODE_ENV': '"production"' },
    plugins: [{
      name: 'badge-platform',
      setup(builder) {
        builder.onResolve({ filter: /^react-native$|^react-native-unistyles$/ },
          args => ({ path: args.path, namespace: 'badge-platform' }));
        builder.onLoad({ filter: /.*/, namespace: 'badge-platform' }, args => ({
          loader: 'tsx', resolveDir: resolve('.'),
          contents: args.path === 'react-native' ? `
            import React from 'react';
            function flatten(style) {
              const { _web, ...native } = Object.assign({}, ...[style].flat(Infinity));
              return {...native, ..._web};
            }
            export const Platform = {OS:'web'};
            export const Keyboard = {};
            export const useWindowDimensions = () => ({width:390,height:844});
            export const View = ({children,style}) => <div style={flatten(style)}>{children}</div>;
            export const Text = ({children,style}) => <span style={flatten(style)}>{children}</span>;
          ` : `
            import React from 'react';
            import { initialTheme, resolveTheme } from './packages/theme/src/theme';
            const context = React.createContext(resolveTheme(initialTheme));
            export const ThemeFixture = context.Provider;
            export const useUnistyles = () => ({theme:React.useContext(context)});
            export const StyleSheet = {create:fn=>fn(resolveTheme(initialTheme))};
          `,
        }));
      },
    }],
  });
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const context = await browser.newContext({ viewport: { width: 390, height: 900 } });
    const page = await context.newPage();
    await page.setContent('<main id="root"></main>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    await expect(page.getByText('#FF0000', { exact: true })).toHaveCount(8);
    // Measured from pixels: axe reports text over a gradient as incomplete, never as a violation.
    const red = await page.getByText('#FF0000', { exact: true }).first().evaluate(node =>
      node.parentElement ? getComputedStyle(node.parentElement).backgroundColor.match(/\d+/g)?.map(Number) : null);
    const measured = await lowestContrasts(page);
    assert.equal(measured.length, 56);
    assert.deepEqual(measured.filter(item => item.lowest < 4.5).map(item => `${item.label} ${item.lowest.toFixed(2)}:1`), []);
    const [r, g, b] = red ?? [];
    assert.ok(r !== undefined && g !== undefined && b !== undefined);
    assert.ok(r > g && r > b, 'The package hue remains visible in its label surface');
  } finally {
    await browser.close();
  }
});

test('neutral pills and package labels are light on light pages, and dark on media in every theme', () => {
  const channels = (color: string) => (parseHex(color) ?? color.match(/\d+/g)!.map(Number)) as number[];
  const bright = (color: string) => channels(color).reduce((sum, value) => sum + value, 0) / 3 > 128;
  for (const document of builtInThemes) {
    const theme = resolveTheme(document);
    const light = theme.shell.light;
    assert.equal(bright(pill(theme, { tone: 'neutral' }).backgroundColor), light, `${document.id}: neutral`);
    assert.equal(bright(pill(theme, { hue: '#0A7D00' }).backgroundColor), light, `${document.id}: package label`);
    assert.equal(bright(pill(theme, { hue: '#0A7D00', palette: 'media' }).backgroundColor), false, `${document.id}: package label on media`);
    for (const fill of [theme.pills.neutral.surface, theme.pills.neutral.top])
      assert.ok(contrast(channels(theme.pills.neutral.text), channels(fill)) >= 4.5, `${document.id}: neutral ink`);
  }
});
