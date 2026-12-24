/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { dirname, join, resolve } from 'node:path';
import { chromium, type Page } from '@playwright/test';
import ts from 'typescript';
import {
  LEVEL_STARS, levelStarsRank,
  levelStarsAvailableWidth, levelStarsCollapsed,
} from '../../packages/ui/src/LevelStars.types';
import { contrast, parseHex, type Rgb } from '../../packages/ui/src/primitives/Contrast';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

test('display ranks are integral and bounded to seven', () => {
  // Given package ranks and invalid boundary inputs, when preparing display rank,
  // then the result never requests a negative, fractional or unbounded star row.
  const ranks = [-Infinity, -1, 0, NaN, 1, 3.9, 7, 8, Infinity];
  assert.deepEqual(ranks.map(levelStarsRank), [0, 0, 0, 0, 1, 3, 7, 7, 7]);
});

test('auto collapse uses exactly half each same-line gap after margin', () => {
  // Given the v2 fixture: a ten-pixel word with 32-pixel gaps on both sides.
  const layout = {
    word: { x: 10, y: 0, width: 10, height: 10 },
    previous: { x: -27, y: 0, width: 5, height: 10 },
    next: { x: 52, y: 0, width: 10, height: 10 },
  };
  // When measuring with and without the eight-pixel clearance.
  const ordinary = levelStarsAvailableWidth(layout);
  const spaced = levelStarsAvailableWidth(layout, 8);
  // Then 40 pixels fit only without the clearance; equality must also fit.
  assert.equal(ordinary, 42);
  assert.equal(spaced, 34);
  assert.equal(levelStarsCollapsed('auto', 40, ordinary), false);
  assert.equal(levelStarsCollapsed('auto', 40, spaced), true);
  assert.equal(levelStarsCollapsed('auto', 34, spaced), false);
});

test('missing and off-line siblings are unbounded while overlapping gaps clamp to zero', () => {
  // Given a word with neighbors at the exact half-height line threshold.
  const word = { x: 10, y: 0, width: 10, height: 10 };
  const previous = { x: 9, y: 5, width: 5, height: 10 };
  const next = { x: 17, y: 5, width: 10, height: 10 };
  // When siblings overlap, move beyond that threshold, or are absent.
  const overlap = levelStarsAvailableWidth({ word, previous, next }, 8);
  const wrapped = levelStarsAvailableWidth({ word, previous, next: { ...next, y: 5.01 } }, 8);
  const edge = levelStarsAvailableWidth({ word, previous });
  // Then overlap adds no space, and either unbounded side preserves v2 behavior.
  assert.equal(overlap, 10);
  assert.equal(wrapped, Infinity);
  assert.equal(edge, Infinity);
});

test('collapse modes and native word-width fallback use the selected star size', () => {
  // Given the three reference sizes and an exact-width native parent.
  for (const size of ['small', 'medium', 'large'] as const) {
    const needed = 4 * LEVEL_STARS.sizes[size].star;
    // When applying each policy, then only auto depends on available width.
    assert.equal(levelStarsCollapsed('auto', needed, needed), false);
    assert.equal(levelStarsCollapsed('auto', needed, needed - 1), true);
    assert.equal(levelStarsCollapsed('always', needed, Infinity), true);
    assert.equal(levelStarsCollapsed('never', needed, 0), false);
  }
});

/** Transpile just the owners in memory; no server, app build or output files. */
async function rendererModules(): Promise<Record<string, string>> {
  const require = createRequire(resolve('package.json'));
  const modules: Record<string, string> = {};
  for (const [name, packageName, file] of [
    ['react', 'react', 'react.production.js'],
    ['react/jsx-runtime', 'react', 'react-jsx-runtime.production.js'],
    ['scheduler', 'scheduler', 'scheduler.production.js'],
    ['react-dom', 'react-dom', 'react-dom.production.js'],
    ['react-dom/client', 'react-dom', 'react-dom-client.production.js'],
  ]) {
    modules[name] = await readFile(join(dirname(require.resolve(`${packageName}/package.json`)), 'cjs', file), 'utf8');
  }
  const transpile = async (file: string) => ts.transpileModule(await readFile(resolve(file), 'utf8'), {
    fileName: file,
    compilerOptions: { module: ts.ModuleKind.CommonJS, target: ts.ScriptTarget.ES2022, jsx: ts.JsxEmit.ReactJSX },
  }).outputText;
  modules['@mlearn/theme/document'] = await transpile('packages/theme/src/document.ts');
  for (const file of ['primitives/Contrast.ts', 'wordColor.ts', 'LevelStars.types.ts', 'LevelStars.web.tsx']) {
    modules[`./${file.replace(/\.tsx?$/, '')}`] = await transpile(`packages/ui/src/${file}`);
  }
  return modules;
}

function rendererScript(modules: Readonly<Record<string, string>>): string {
  return `window.starTest = (() => {
    const sources = ${JSON.stringify(modules)}, cache = new Map(), roots = new Map();
    function load(name) {
      if (cache.has(name)) return cache.get(name).exports;
      const module = { exports: {} };
      cache.set(name, module);
      new Function('require', 'module', 'exports', sources[name])(load, module, module.exports);
      return module.exports;
    }
    const React = load('react'), { createRoot } = load('react-dom/client');
    const { flushSync } = load('react-dom'), { LevelStars } = load('./LevelStars.web');
    const counts = { created: 0, observed: new Set(), observeCalls: 0, unobserved: 0, disconnected: 0 };
    const NativeObserver = window.ResizeObserver;
    window.ResizeObserver = class extends NativeObserver {
      constructor(callback) { super(callback); counts.created++; }
      observe(element, options) { counts.observed.add(element); counts.observeCalls++; super.observe(element, options); }
      unobserve(element) { counts.observed.delete(element); counts.unobserved++; super.unobserve(element); }
      disconnect() { counts.observed.clear(); counts.disconnected++; super.disconnect(); }
    };
    return {
      counts,
      render(id, props) {
        if (!roots.has(id)) roots.set(id, createRoot(document.getElementById(id)));
        flushSync(() => roots.get(id).render(React.createElement(LevelStars, props)));
      },
      unmount(id) {
        flushSync(() => roots.get(id).unmount());
        roots.delete(id);
      }
    };
  })();`;
}

test('real renderer preserves rank, measured collapse and shared observer cleanup',
  { timeout: 30_000 }, async () => {
    // Given the real React renderer and ResizeObserver, not a DOM/layout mock.
    const modules = await rendererModules();
    const browser = await chromium.launch({ headless: true });
    try {
      const page = await browser.newPage();
      const errors: string[] = [];
      page.on('pageerror', error => errors.push(error.message));
      await page.setContent(`<style>
        #line { display:flex; gap:32px; align-items:flex-start }
        #line > span { display:inline-block; position:relative; width:10px; height:10px; overflow:visible }
        #before { width:5px !important }
      </style><div id="line"><span id="before"></span><span id="word"></span><span id="after"></span></div>`);
      await page.addScriptTag({ content: rendererScript(modules) });
      const render = (props: object) => page.evaluate(`starTest.render('word', ${JSON.stringify(props)})`);

      // When rendering ranks, size variants and forced compact mode.
      for (let rank = 1; rank <= 7; rank++) {
        await render({ rank, label: `rank ${rank}`, collapse: 'never' });
        assert.equal(await page.locator('#word [data-level-star]').count(), rank);
        assert.equal(await page.locator('#word [role="img"]').getAttribute('aria-label'), `rank ${rank}`);
        assert.equal(await page.locator('#word svg').first().getAttribute('width'), '10');
      }
      for (const [size, pixels] of [['small', 6], ['large', 14]] as const) {
        await render({ rank: 4, label: 'rank 4', collapse: 'never', size });
        assert.equal(await page.locator('#word svg').first().getAttribute('width'), String(pixels));
      }
      await render({ rank: 9, label: 'bounded rank', collapse: 'always' });
      assert.equal(await page.locator('#word [data-level-star]').count(), 1);
      assert.equal(await page.locator('#word [data-level-stars-count]').textContent(), '7');
      await render({ rank: 0, label: 'no rank' });
      assert.equal(await page.locator('#word [data-level-stars]').count(), 0);

      // Given two rows sharing the same word/sibling observations.
      await page.evaluate(`starTest.unmount('word');
        starTest.render('before', { rank:2, label:'rank 2' });
        starTest.render('word', { rank:4, label:'rank 4' });`);
      assert.equal(await page.locator('#word [data-level-stars-count]').textContent(), '4');
      assert.deepEqual(await page.evaluate(`({
        created:starTest.counts.created, observed:starTest.counts.observed.size,
        observeCalls:starTest.counts.observeCalls
      })`), { created: 1, observed: 4, observeCalls: 4 });

      // When the actual word grows to the exact fit threshold, subscribe first.
      await page.evaluate(`new Promise((resolve, reject) => {
        const row = document.querySelector('#word [data-level-stars]');
        const observer = new MutationObserver(() => {
          if (row.dataset.collapsed === 'false') {
            clearTimeout(deadline); observer.disconnect(); resolve();
          }
        });
        const deadline = setTimeout(() => {
          observer.disconnect(); reject(new Error('Resize did not expand stars'));
        }, 10000);
        observer.observe(row, { attributes:true, attributeFilter:['data-collapsed'] });
        document.getElementById('word').style.width = '16px';
      })`);
      // Then measured auto mode expands, and removing one row retains shared refs.
      assert.equal(await page.locator('#word [data-level-star]').count(), 4);
      await page.evaluate(`starTest.unmount('before')`);
      assert.equal(await page.evaluate('starTest.counts.unobserved'), 0);
      await page.evaluate(`starTest.unmount('word')`);
      assert.deepEqual(await page.evaluate(`({
        observed:starTest.counts.observed.size, unobserved:starTest.counts.unobserved,
        disconnected:starTest.counts.disconnected
      })`), { observed: 0, unobserved: 4, disconnected: 1 });
      assert.deepEqual(errors, []);
    } finally {
      await browser.close();
    }
  });

/** The colour that fills most of an element's pixels, apart from the page behind it and a glow's faint light on it. */
async function drawnInk(page: Page, selector: string, behind: Rgb): Promise<Rgb> {
  const png = (await page.locator(selector).first().screenshot()).toString('base64');
  return page.evaluate(async ({ png, behind }) => {
    const image = new Image();
    image.src = `data:image/png;base64,${png}`;
    await image.decode();
    const context = Object.assign(document.createElement('canvas'), { width: image.width, height: image.height }).getContext('2d');
    if (!context) throw new Error('Canvas unavailable');
    context.drawImage(image, 0, 0);
    const { data } = context.getImageData(0, 0, image.width, image.height);
    const counts = new Map<string, number>();
    for (let at = 0; at < data.length; at += 4) {
      const pixel = [data[at], data[at + 1], data[at + 2]];
      if (pixel.some((channel, index) => Math.abs(channel - behind[index]) > 60)) counts.set(pixel.join(), (counts.get(pixel.join()) ?? 0) + 1);
    }
    const [ink] = [...counts].sort((left, right) => right[1] - left[1]);
    return ink ? ink[0].split(',').map(Number) : behind;
  }, { png, behind: [...behind] });
}

test('every level reads at 4.5:1 on a light and a dark page, as a star and as a digit', { timeout: 60_000 }, async () => {
  const modules = await rendererModules();
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage({ deviceScaleFactor: 8 });
    const failures: string[] = [];
    for (const document of builtInThemes) {
      const theme = resolveTheme(document);
      const behind = parseHex(theme.surfaceRoles.page.background);
      assert.ok(behind, `${document.id}: page colour`);
      await page.setContent(`<body style="margin:0;background:${theme.surfaceRoles.page.background}">
        <span id="word" style="position:relative;display:inline-block;margin:40px;width:90px;height:30px;color:${theme.colors.text}"></span></body>`);
      await page.addScriptTag({ content: rendererScript(modules) });
      for (let rank = 1; rank <= 7; rank++) {
        for (const [collapse, selector] of [['never', '#word svg'], ['always', '#word [data-level-stars-count]']] as const) {
          await page.evaluate(`starTest.render('word', ${JSON.stringify({ rank, label: 'rank', collapse, page: theme.surfaceRoles.page.background })})`);
          const ratio = contrast(await drawnInk(page, selector, behind), behind);
          if (ratio < 4.5) failures.push(`${document.id} level ${rank} ${collapse === 'never' ? 'star' : 'digit'} ${ratio.toFixed(2)}:1`);
        }
      }
    }
    assert.deepEqual(failures, []);
  } finally {
    await browser.close();
  }
});

test('auto collapse respects bounded flex rows during resize', { timeout: 30_000 }, async () => {
  const modules = await rendererModules();
  const browser = await chromium.launch({ headless: true });
  try {
    const page = await browser.newPage();
    await page.setContent(`<style>
      #line { display:flex; justify-content:center; width:100px; border:1px solid }
      #word { display:inline-block; position:relative; flex:none; width:18px; height:44px }
    </style><div id="line"><span id="word">道</span></div>`);
    await page.addScriptTag({ content: rendererScript(modules) });
    await page.evaluate(`starTest.render('word', { rank:5, label:'rank five' })`);
    assert.equal(await page.locator('#word [data-level-star]').count(), 5);

    // The word keeps its size while the containing row loses annotation room.
    await page.evaluate(`new Promise((resolve, reject) => {
      const stars = document.querySelector('#word [data-level-stars]');
      const initialLayout = new ResizeObserver(() => {
        initialLayout.disconnect();
        document.getElementById('line').style.width = '30px';
      });
      const observer = new MutationObserver(() => {
        if (stars.dataset.collapsed === 'true') {
          clearTimeout(deadline); observer.disconnect(); resolve();
        }
      });
      const deadline = setTimeout(() => {
        initialLayout.disconnect(); observer.disconnect(); reject(new Error('Row resize did not collapse annotations'));
      }, 5000);
      observer.observe(stars, { attributes:true, attributeFilter:['data-collapsed'] });
      initialLayout.observe(document.getElementById('word'));
    })`);
    assert.equal(await page.locator('#word [data-level-star]').count(), 1);
    assert.equal(await page.locator('#word [data-level-stars-count]').textContent(), '5');
    await page.evaluate(`starTest.unmount('word')`);
  } finally {
    await browser.close();
  }
});
