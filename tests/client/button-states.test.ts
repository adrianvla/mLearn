/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import { build } from 'esbuild';
import { chromium, type Page } from '@playwright/test';
import { contrast, legibleContrast, mix, type Rgb } from '../../packages/ui/src/primitives/Contrast';

type Probe = { readonly theme: string; readonly name: string; readonly state: string; readonly fill: string; readonly ink: string };

/** A computed `rgb()`/`rgba()` colour laid over an opaque one. */
const over = (color: string, base: Rgb): Rgb => {
  const [r, g, b, a = 1] = color.match(/[\d.]+/g)!.map(Number);
  return mix([r, g, b], base, a);
};
const opaque = (color: string): Rgb => over(color, [0, 0, 0]);

/** The real Button and SegmentedControl on react-native-web; the stylesheet applies `_web` as Unistyles does on the web. */
const bundleButtons = () => build({
    stdin: { loader: 'tsx', resolveDir: resolve('.'), contents: `
      import React from 'react';
      import { createRoot } from 'react-dom/client';
      import { flushSync } from 'react-dom';
      import { Button } from './packages/ui/src/Button';
      import { Badge } from './packages/ui/src/Badge';
      import { FailureNotice } from './packages/ui/src/FailureNotice';
      import { SegmentedControl } from './packages/ui/src/SegmentedControl';
      import { OnSurface, Surface } from './packages/ui/src/primitives/Ground';
      import { Text } from './packages/ui/src/primitives/Text';
      import { InteractionStateOverride } from './packages/ui/src/primitives/InteractionState';
      import { builtInThemes, resolveTheme } from './packages/theme/src/theme';
      const root = createRoot(document.getElementById('root'));
      window.renderDisabled = id => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<div id="pane" style={{ background: window.__theme.colors.background, width: 760, padding: 16, display: 'flex', gap: 12 }}>
          <Button label="Practise selected" variant="primary" disabled onPress={() => {}} />
          <Button label="Add to Material" variant="secondary" disabled onPress={() => {}} />
          <InteractionStateOverride state={{ pressed: true }}><Button label="Pressed" variant="primary" onPress={() => {}} /></InteractionStateOverride>
        </div>));
      };
      window.renderPadded = id => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<InteractionStateOverride state={{ hovered: true }}>
          <OnSurface role="overlay"><Button label="Refresh" icon="sync" iconOnly variant="quiet" size="compact" onPress={() => {}} />
          <Button label="Details" variant="disclosure" size="compact" onPress={() => {}} /></OnSurface>
          <Button label="More" icon="more" iconOnly variant="secondary" size="compact" onPress={() => {}} />
        </InteractionStateOverride>));
      };
      window.renderOnPanel = (id, hovered) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<div style={{ background: window.__theme.media.panel, padding: 16 }}>
          <InteractionStateOverride state={hovered ? { hovered: true } : null}>
            <OnSurface role="overlay"><Button label="Retry" variant="secondary" size="compact" onPress={() => {}} /></OnSurface>
          </InteractionStateOverride>
        </div>));
      };
      // Every kind of button that carries a detail, and every kind that can be destructive, on the page and in a dialog.
      window.renderOn = (id, hovered, ground, kind) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        const media = ground === 'media';
        const background = media ? window.__theme.media.panel : ground === 'dialog' ? window.__theme.surfaceRoles.raised.background : window.__theme.colors.background;
        flushSync(() => root.render(<div id="pane" style={{ background, width: 700, padding: 16, display: 'flex', flexWrap: 'wrap', gap: 12 }}>
          <OnSurface role={media ? 'overlay' : 'page'}><InteractionStateOverride state={hovered ? { hovered: true } : null}>
            {kind === 'detail' ? (media ? ['dictionary'] : ['navigation', 'secondary']).map(variant =>
              <Button key={variant} label={variant} detail="Your patient tutor" variant={variant} size="compact" onPress={() => {}} />)
              : ['primary', 'secondary', 'quiet'].flatMap(variant => ['neutral', 'negative'].map(tone =>
                <Button key={variant + tone} label={variant + ' ' + tone} variant={variant} tone={tone} size="compact" onPress={() => {}} />))}
          </InteractionStateOverride></OnSurface>
        </div>));
      };
      // The same things on each surface, and none is told where it stands. The roles lie in each other, the last holds them.
      window.renderStanding = (id, roles) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        const things = <>
          <Text>Text</Text>
          {['secondary', 'quiet', 'disclosure', 'option'].map(variant => <Button key={variant} label={variant} variant={variant} size="compact" onPress={() => {}} />)}
          <Badge label="Badge" variant="label" />
          <FailureNotice message="Notice"><Button label="Retry" variant="secondary" size="compact" onPress={() => {}} /></FailureNotice>
          <SegmentedControl value="one" onValueChange={() => {}} options={[{ value: 'one', label: 'One' }]} />
        </>;
        flushSync(() => root.render(roles.reduceRight((inner, role) => <Surface role={role}>{inner}</Surface>, things)));
        return { light: [window.__theme.colors.text, window.__theme.colors.muted], dark: [window.__theme.media.text, window.__theme.media.muted] };
      };
      window.renderChoices = (id, hovered) => {
        window.__theme = resolveTheme(builtInThemes.find(theme => theme.id === id));
        flushSync(() => root.render(<div id="pane" style={{ background: window.__theme.colors.background, width: 360, padding: 8 }}>
          <InteractionStateOverride state={hovered ? { hovered: true } : null}>
            {[false, true].map(selected => <Button key={String(selected)} variant="navigation" size="row"
              label={selected ? 'Selected' : 'Other'} meta="Dec 21" description="Conversation"
              accessibilityState={{ selected }} onPress={() => {}} />)}
            <SegmentedControl value="chats" onValueChange={() => {}}
              options={[{ value: 'chats', label: 'Chats' }, { value: 'contacts', label: 'Contacts' }]} />
          </InteractionStateOverride>
        </div>));
      };
    ` },
    bundle: true, write: false, format: 'iife', platform: 'browser', jsx: 'automatic', jsxImportSource: resolve('tests/client/worded'),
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
            const web = style => style && typeof style === 'object' && style._web ? (({ _web, ...rest }) => ({ ...rest, ..._web }))(style) : style;
            export const StyleSheet = { create: factory => new Proxy({}, { get: (_, key) => {
              const entry = factory(window.__theme)[key];
              return typeof entry === 'function' ? (...args) => web(entry(...args)) : web(entry);
            } }) };
            export const useUnistyles = () => ({ theme: window.__theme });
          ` : args.path === '@rn-primitives/portal' ? `
            export const Portal = () => null, PortalHost = Portal;
          ` : `
            export default () => null;
            export const Path = () => null;
          `,
        }));
      },
    }],
  });

async function withButtons(width: number, run: (page: Page) => Promise<void>) {
  const bundle = await bundleButtons();
  assert.ok(bundle.outputFiles[0]);
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ viewport: { width, height: 400 } });
    const errors: string[] = [];
    page.on('pageerror', error => errors.push(error.message));
    await page.setContent('<div id="root"></div>');
    await page.addScriptTag({ content: bundle.outputFiles[0].text });
    await run(page);
    assert.deepEqual(errors, []);
  } finally {
    await browser.close();
  }
}

test('hovered list rows and segments stay below the selection and keep their secondary ink legible in both themes', { timeout: 60_000 }, () =>
  withButtons(400, async page => {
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
      for (const [other, selected] of [['Other', 'Selected'], ['Contacts', 'Chats']]) {
        const hovered = find(theme, 'hover', other);
        assert.ok(lift(hovered) > lift(find(theme, 'rest', other)), `${theme} ${other}: hover shows`);
        assert.ok(lift(hovered) < lift(find(theme, 'rest', selected)), `${theme} ${other}: hover ${lift(hovered).toFixed(3)} stays below selected ${lift(find(theme, 'rest', selected)).toFixed(3)}`);
        assert.notDeepEqual(fill(find(theme, 'hover', selected)), fill(find(theme, 'rest', selected)), `${theme} ${selected}: hover shows on the selection`);
      }
    }
  }));

test('a disabled primary action paints the same plate as any disabled control, not the pressed or recessed one', { timeout: 60_000 }, () =>
  withButtons(760, async page => {
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) {
      await page.evaluate(`renderDisabled(${JSON.stringify(id)})`);
      const plate = (name: string) => page.getByRole('button', { name, exact: true }).evaluate(element => {
        const style = getComputedStyle(element);
        return { top: style.borderTopColor, bottom: style.borderBottomColor, padding: style.borderTopWidth, shadow: style.boxShadow };
      });
      const [primary, secondary, pressed] = [await plate('Practise selected'), await plate('Add to Material'), await plate('Pressed')];
      // Given pointer controls whose hit box extends past the painted surface.
      assert.ok(Number.parseFloat(secondary.padding) > 1, `${id}: pointer hit padding ${secondary.padding}`);
      // Then the disabled primary leaves that padding unpainted, like the disabled secondary, and has no pressed inset.
      assert.deepEqual([primary.top, primary.bottom], [secondary.top, secondary.bottom], `${id}: disabled primary pad ${primary.top}`);
      assert.notEqual(primary.shadow, pressed.shadow, `${id}: disabled is not pressed`);
    }
  }));

test('a hovered pointer button never paints the hit padding above and below its surface', { timeout: 60_000 }, () =>
  withButtons(1280, async page => {
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) {
      await page.evaluate(`renderPadded(${JSON.stringify(id)})`);
      const edges = await page.evaluate(() => [...document.querySelectorAll('button, [role="button"]')].map(node => {
        const { borderTopWidth, borderTopColor } = getComputedStyle(node);
        return { name: node.getAttribute('aria-label'), padded: parseFloat(borderTopWidth) > 1, color: borderTopColor };
      }));
      assert.equal(edges.filter(edge => edge.padded).length, 3, id);
      for (const edge of edges) assert.equal(edge.color, 'rgba(0, 0, 0, 0)', `${id} ${edge.name}`);
    }
  }));

test('a button on the dark panel is painted lighter under the pointer, also where a blurred layer covers its fill', { timeout: 60_000 }, () =>
  withButtons(1280, async page => {
    const painted = async (id: string, hovered: boolean) => {
      await page.evaluate(`renderOnPanel(${JSON.stringify(id)}, ${hovered})`);
      const source = (await page.getByRole('button', { name: 'Retry', exact: true }).screenshot()).toString('base64');
      return page.evaluate(async data => {
        const image = new Image();
        image.src = `data:image/png;base64,${data}`;
        await image.decode();
        const canvas = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height });
        const context = canvas.getContext('2d')!;
        context.drawImage(image, 0, 0);
        return context.getImageData(6, Math.round(image.height / 2), 1, 1).data[0];
      }, source);
    };
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) {
      const [rest, hovered] = [await painted(id, false), await painted(id, true)];
      assert.ok(hovered - rest >= 14, `${id}: the fill goes from ${rest} to ${hovered} of 255`);
    }
  }));

/** What each button of the pane paints: its ink, its fill over the pane, and whether a gradient lies on it. */
const paints = (page: Page, id: string, hovered: boolean, ground: string, kind: string) => page.evaluate(({ id, hovered, ground, kind }) => {
  (window as unknown as { renderOn: (...args: unknown[]) => void }).renderOn(id, hovered, ground, kind);
  const pane = getComputedStyle(document.getElementById('pane')!).backgroundColor;
  return [...document.querySelectorAll('[role="button"], button')].map(node => {
    const style = getComputedStyle(node);
    const leaves = [...node.querySelectorAll('div, span')].filter(child => !child.childElementCount && child.textContent);
    return { name: node.getAttribute('aria-label') ?? '', pane, fill: style.backgroundColor, image: style.backgroundImage,
      ink: getComputedStyle(leaves.at(-1)!).color };
  });
}, { id, hovered, ground, kind });

test('the detail beside a choice reads at 4.5:1 on whatever it stands on, in both themes', { timeout: 60_000 }, () =>
  withButtons(760, async page => {
    const weak: string[] = [];
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) for (const ground of ['page', 'dialog', 'media']) for (const hovered of [false, true])
      for (const paint of await paints(page, id, hovered, ground, 'detail')) {
        const found = contrast(opaque(paint.ink), over(paint.fill, opaque(paint.pane)));
        if (found < legibleContrast) weak.push(`${id} ${ground} ${paint.name}${hovered ? ' hovered' : ''}: ${found.toFixed(2)}`);
      }
    assert.deepEqual(weak, []);
  }));

test('a destructive action is red in its words, and filled only as the primary action that confirms it', { timeout: 60_000 }, () =>
  withButtons(760, async page => {
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) for (const ground of ['page', 'dialog', 'media']) for (const hovered of [false, true]) {
      const painted = new Map((await paints(page, id, hovered, ground, 'tone')).map(paint => [paint.name, paint]));
      for (const variant of ['primary', 'secondary', 'quiet']) {
        const [plain, negative] = [painted.get(`${variant} neutral`)!, painted.get(`${variant} negative`)!];
        const at = `${id} ${ground} ${variant}${hovered ? ' hovered' : ''}`;
        assert.notEqual(negative.ink, plain.ink, `${at}: red words`);
        const surfaces = [negative, plain].map(paint => [paint.fill, paint.image]);
        if (variant === 'primary') assert.notDeepEqual(surfaces[0], surfaces[1], `${at}: filled`);
        else assert.deepEqual(surfaces[0], surfaces[1], `${at}: no fill of its own`);
        const read = contrast(opaque(negative.ink), over(negative.fill, opaque(negative.pane)));
        assert.ok(read >= legibleContrast, `${at}: ${read.toFixed(2)}`);
      }
    }
  }));

/** The ink of every text that is drawn, without doubles. */
const inks = (page: Page, id: string, roles: readonly string[]) => page.evaluate(({ id, roles }) => {
  const { light, dark } = (window as unknown as { renderStanding: (id: string, roles: readonly string[]) => { light: string[]; dark: string[] } }).renderStanding(id, roles);
  const drawn = [...document.querySelectorAll('#root div, #root span')].filter(node => !node.childElementCount && node.textContent);
  const [onLight, onDark] = [light, dark].map(inks => inks.map(color => {
    const probe = Object.assign(document.createElement('i'), { style: `color: ${color}` });
    document.body.append(probe);
    const computed = getComputedStyle(probe).color;
    probe.remove();
    return computed;
  }));
  return { light: onLight!, dark: onDark!, drawn: drawn.map(node => ({ text: node.textContent, ink: getComputedStyle(node).color })) };
}, { id, roles });

test('a control takes its ink from the surface it stands on, and nothing tells it', { timeout: 60_000 }, () =>
  withButtons(760, async page => {
    const standing: readonly (readonly [readonly string[], 'light' | 'dark'])[] = [
      ...['page', 'pane', 'bar', 'tile', 'raised', 'message'].map(role => [[role], 'light'] as const),
      ...['stage', 'overlay', 'overlayBar', 'popover', 'translation'].map(role => [[role], 'dark'] as const),
      // A panel of the page inside a dark screen, glass over the page, and a well, which is part of what it lies in.
      [['stage', 'pane'], 'light'], [['stage', 'raised'], 'light'], [['page', 'overlay'], 'dark'],
      [['page', 'inset'], 'light'], [['overlay', 'inset'], 'dark'], [['stage', 'tile', 'inset'], 'light'],
    ];
    const wrong: string[] = [];
    for (const id of ['mlearn.dark-quartz', 'mlearn.quartz']) for (const [roles, expected] of standing) {
      const found = await inks(page, id, roles);
      assert.equal(found.drawn.length, 9, 'everything is drawn');
      for (const { text, ink } of found.drawn) if (!found[expected].includes(ink)) wrong.push(`${id} ${roles.join(' > ')} ${text}: ${ink}`);
    }
    assert.deepEqual(wrong, []);
  }));
