/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium } from '@playwright/test';
import { contrast, legibleContrast, mix, type Rgb } from '../../packages/ui/src/primitives/Contrast';

type Probe = { readonly theme: string; readonly name: string; readonly state: string; readonly fill: string; readonly ink: string };

/** A computed `rgb()`/`rgba()` colour laid over an opaque one. */
const over = (color: string, base: Rgb): Rgb => {
  const [r, g, b, a = 1] = color.match(/[\d.]+/g)!.map(Number);
  return mix([r, g, b], base, a);
};
const opaque = (color: string): Rgb => over(color, [0, 0, 0]);

test('hovered list rows and segments stay below the selection and keep their secondary ink legible in both themes', { timeout: 60_000 }, async () => {
  // Given the real Button and its theme roles, on each built-in theme's pane, with hover forced the way the gallery forces it.
  const bundle = await build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { flushSync } from 'react-dom';
      import { Button } from './packages/ui/src/Button';
      import { SegmentedControl } from './packages/ui/src/SegmentedControl';
      import { InteractionStateOverride } from './packages/ui/src/primitives/InteractionState';
      import { builtInThemes, resolveTheme } from './packages/theme/src/theme';
      const root = createRoot(document.getElementById('root'));
      window.renderChoices = (id, hovered) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<div id="pane" style={{ background: window.__theme.colors.background, width: 360, padding: 8 }}>
          <InteractionStateOverride state={hovered ? { hovered: true } : null}>
            {[false, true].map(selected => <Button key={String(selected)} variant="navigation" size="row"
              label={selected ? 'Selected' : 'Other'} meta="Dec 21" description="Conversation"
              accessibilityState={{ selected }} onPress={() => {}} />)}
            <SegmentedControl value="chats" onValueChange={() => {}}
              options={[{ value: 'chats', label: 'Chats' }, { value: 'people', label: 'People' }]} />
          </InteractionStateOverride>
        </div>));
      };
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic',
    alias: { 'react-native': 'react-native-web' },
    resolveExtensions: ['.web.tsx', '.web.ts', '.tsx', '.ts', '.web.js', '.js', '.mjs', '.json'],
    define: { 'process.env.NODE_ENV': '"production"', 'process.env.EXPO_OS': '"web"', __DEV__: 'false', global: 'window' },
    plugins: [{
      name: 'choice-host',
      setup(builder) {
        builder.onResolve({ filter: /^react-native-unistyles$|^@rn-primitives\/portal$|^react-native-svg$/ },
          args => ({ path: args.path, namespace: 'choice-host' }));
        builder.onLoad({ filter: /.*/, namespace: 'choice-host' }, args => ({
          loader: 'tsx', resolveDir: resolve('.'), contents: args.path === 'react-native-unistyles' ? `
            // Each style lookup reads the theme of the current render, as Unistyles' runtime does.
            export const StyleSheet = { create: factory => new Proxy({}, { get: (_, key) => factory(window.__theme)[key] }) };
            export const useUnistyles = () => ({ theme: window.__theme });
          ` : args.path === '@rn-primitives/portal' ? `
            export const Portal = () => null;
          ` : `
            export default () => null;
            export const Path = () => null;
          `,
        }));
      },
    }],
  });
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width: 400, height: 400 } });
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    const probes: Probe[] = [];
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) {
      for (const hovered of [false, true]) {
        await page.evaluate(`renderChoices(${JSON.stringify(id)}, ${hovered})`);
        probes.push(...await page.evaluate(({ theme, state }) => {
          const pane = getComputedStyle(document.getElementById('pane')!).backgroundColor;
          return [...document.querySelectorAll('[role="button"], button')].map(node => {
            const element = node as HTMLElement;
            // A segment sits on its track; a row sits directly on the pane.
            const track = element.parentElement?.parentElement;
            const trackFill = track && track.id !== 'pane' ? getComputedStyle(track).backgroundColor : 'rgba(0, 0, 0, 0)';
            const secondary = [...element.querySelectorAll('div')].find(child => child.textContent === 'Conversation');
            return { theme, state, name: element.textContent ?? '', ink: getComputedStyle(secondary ?? element).color,
              fill: JSON.stringify([pane, trackFill, getComputedStyle(element).backgroundColor]) };
          });
        }, { theme: id, state: hovered ? 'hover' : 'rest' }));
      }
    }
    assert.deepEqual(errors, []);
    const fill = (probe: Probe) => {
      const [pane, track, own] = JSON.parse(probe.fill) as [string, string, string];
      return over(own, over(track, opaque(pane)));
    };
    const find = (theme: string, state: string, name: string) => {
      const probe = probes.find(item => item.theme === theme && item.state === state && item.name.startsWith(name));
      assert.ok(probe, `${theme} ${state} ${name} rendered`);
      return probe;
    };
    for (const theme of ['mlearn.dark-quartz', 'mlearn.quartz']) {
      const pane = opaque(JSON.parse(find(theme, 'rest', 'Other').fill)[0]);
      const lift = (probe: Probe) => contrast(fill(probe), pane);
      // Then a row's secondary line reads at 4.5:1 whether or not it is selected or hovered.
      for (const state of ['rest', 'hover']) for (const name of ['Other', 'Selected']) {
        const probe = find(theme, state, name);
        assert.ok(contrast(opaque(probe.ink), fill(probe)) >= legibleContrast,
          `${theme} ${state} ${name}: secondary ${contrast(opaque(probe.ink), fill(probe)).toFixed(2)}:1`);
      }
      // Hover answers the pointer, yet an unselected choice never looks more selected than the selected one.
      for (const [other, selected] of [['Other', 'Selected'], ['People', 'Chats']]) {
        const hovered = find(theme, 'hover', other);
        assert.ok(lift(hovered) > lift(find(theme, 'rest', other)), `${theme} ${other}: hover shows`);
        assert.ok(lift(hovered) < lift(find(theme, 'rest', selected)), `${theme} ${other}: hover ${lift(hovered).toFixed(3)} stays below selected ${lift(find(theme, 'rest', selected)).toFixed(3)}`);
        assert.notDeepEqual(fill(find(theme, 'hover', selected)), fill(find(theme, 'rest', selected)), `${theme} ${selected}: hover shows on the selection`);
      }
    }
  } finally {
    await browser.close();
  }
});
