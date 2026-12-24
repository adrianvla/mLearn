// Fails when a component exported from @mlearn/ui is missing from the UI gallery
// or crashes there. Exports the gallery for web, renders it in Chromium and
// compares the rendered cards with the components the TypeScript extractor found.
// `--no-build` reuses an existing apps/ui-gallery/dist.
import { chromium } from '@playwright/test';
import { execFileSync } from 'node:child_process';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('../..', import.meta.url));
const gallery = path.join(root, 'apps/ui-gallery');
const dist = path.join(gallery, 'dist');
const types = { '.html': 'text/html', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json',
  '.png': 'image/png', '.svg': 'image/svg+xml', '.ttf': 'font/ttf', '.ico': 'image/x-icon' };

if (!process.argv.includes('--no-build')) {
  execFileSync('npm', ['run', 'export:web', '-w', '@mlearn/ui-gallery'], { cwd: root, stdio: 'inherit' });
}
const extracted = JSON.parse(await readFile(path.join(gallery, 'src/generated/props.json'), 'utf8'));
const expected = Object.entries(extracted.modules)
  .flatMap(([module, { components }]) => Object.keys(components).map(name => `${module}#${name}`));

const server = createServer(async (request, response) => {
  const pathname = decodeURIComponent(new URL(request.url ?? '/', 'http://localhost').pathname);
  const file = path.join(dist, path.normalize(pathname));
  const served = file.startsWith(dist) && path.extname(file) ? file : path.join(dist, 'index.html');
  try {
    const body = await readFile(served);
    response.writeHead(200, { 'content-type': types[path.extname(served)] ?? 'application/octet-stream' }).end(body);
  } catch {
    response.writeHead(404).end();
  }
});
await new Promise(resolve => server.listen(0, '127.0.0.1', resolve));
const url = `http://127.0.0.1:${server.address().port}/`;

const browser = await chromium.launch();
const failures = [];

// Runs in Chromium. RN Web maps Pressable/onPress to a click handler, even
// without a role (Panel). Include disabled controls and portalled triggers.
function missingSurfaces(root) {
  const problems = [];
  for (const element of root.querySelectorAll('*')) {
    if (!element.matches('button,a[href],[role="button"],[role="link"],[role="combobox"],[role="pressable"]')
        // React installs a delegated listener on the Expo mount, not an action.
        && !(element.onclick && element !== document.getElementById('root')) && !element.onPress) continue;
    const style = getComputedStyle(element);
    const role = style.getPropertyValue('--mlearn-surface').trim();
    const icon = !element.textContent.trim() && element.querySelector('svg');
    const card = element.closest('[data-testid^="gallery-ok:"]');
    const name = element.getAttribute('aria-label') || element.textContent.trim().slice(0, 60) || element.tagName;
    const owner = card ? `${card.dataset.testid} ${card.firstElementChild.textContent}` : 'gallery';
    if (!role) problems.push(`${owner}: ${name} missing surface`);
    // An icon control is filled, unless its surface declares the approved quiet rest (fill only on hover and press).
    else if (icon && (role !== 'control' || style.backgroundColor === 'rgba(0, 0, 0, 0)'
        && style.getPropertyValue('--mlearn-rest').trim() !== 'quiet'))
      problems.push(`${owner}: ${name} needs visible control (got ${role})`);
  }
  return problems;
}

// Runs in Chromium. A rendered card must show its component: text in a visible colour, an SVG
// with real paint, an image or canvas, or a filled leaf (a bar, a dot). An invalid colour, a
// missing child or an empty list draws nothing and is reported, as is content that lies outside the stage, which clips it. A fixture that renders nothing
// on web by design declares it (`empty` in its fixture), which marks the stage `gallery-stage-empty`.
function emptyStages(root) {
  const transparent = color => color === 'none' || color === 'transparent' || /^rgba\(.*,\s*0\)$/.test(color);
  const shows = (element, frame) => {
    const box = element.getBoundingClientRect();
    if (box.bottom <= frame.top || box.top >= frame.bottom || box.right <= frame.left || box.left >= frame.right) return false;
    const style = getComputedStyle(element);
    if (box.width < 1 || box.height < 1 || style.visibility === 'hidden' || Number(style.opacity) === 0) return false;
    // An icon counts by its drawing as a whole: a flat line has no height of its own.
    if (element instanceof SVGElement) return element.tagName === 'svg' && [...element.querySelectorAll('*')]
      .some(part => !transparent(getComputedStyle(part).stroke) || !transparent(getComputedStyle(part).fill));
    if (['Top', 'Right', 'Bottom', 'Left'].some(side => Number.parseFloat(style[`border${side}Width`]) >= 1
      && !transparent(style[`border${side}Color`]))) return true;
    if (element.tagName === 'IMG' || element.tagName === 'CANVAS') return true;
    if ([...element.childNodes].some(node => node.nodeType === 3 && node.textContent.trim()) && !transparent(style.color)) return true;
    // React Native Web paints an Image as the background of an empty box.
    return element.childElementCount === 0 && (!transparent(style.backgroundColor) || style.backgroundImage.includes('url('));
  };
  return [...root.querySelectorAll('[data-testid^="gallery-ok:"]')].flatMap(card => {
    const stage = card.querySelector('[data-testid^="gallery-stage"]');
    if (!stage || stage.dataset.testid === 'gallery-stage-empty') return [];
    const frame = stage.getBoundingClientRect();
    return [...stage.querySelectorAll('*')].some(element => shows(element, frame)) ? [] : [`${card.dataset.testid} ${card.firstElementChild.textContent}: renders nothing`];
  });
}

try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const empty = `<div data-testid="gallery-ok:Example"><span>label</span><div data-testid="gallery-stage">
    <svg width="20" height="20" fill="none"><path d="M0 0L20 20" stroke="Color"/></svg><span style="color:transparent">hidden</span><div></div></div></div>
    <div data-testid="gallery-ok:Drawn"><span>label</span><div data-testid="gallery-stage"><svg width="20" height="20" fill="none"><path d="M0 10L20 10" stroke="#888"/></svg></div></div>
    <div data-testid="gallery-ok:Bar"><span>label</span><div data-testid="gallery-stage"><div style="width:40px;height:4px;background:#888"></div></div></div>
    <div data-testid="gallery-ok:Picture"><span>label</span><div data-testid="gallery-stage"><div style="width:40px;height:40px;background-image:url(data:image/gif;base64,R0lGODlhAQABAAAAACw=)"></div></div></div>
    <div data-testid="gallery-ok:Outside"><span>label</span><div data-testid="gallery-stage" style="position:relative;height:40px;overflow:hidden"><p style="position:absolute;top:-200px">Text</p></div></div>
    <div data-testid="gallery-ok:Native"><span>label</span><div data-testid="gallery-stage-empty"></div></div>`;
  await page.setContent(empty);
  const emptyExamples = await page.locator('body').evaluate(emptyStages);
  if (JSON.stringify(emptyExamples) !== JSON.stringify(['gallery-ok:Example label: renders nothing', 'gallery-ok:Outside label: renders nothing']))
    throw new Error(`Empty card examples: ${JSON.stringify(emptyExamples)}`);
  // Exercise the same browser check on allowed and forbidden examples. A
  // parent surface must not cover up a missing one on a nested target.
  const reset = ':where(*) { --mlearn-surface: initial; --mlearn-rest: initial }';
  const svg = '<svg width="8" height="8"></svg>';
  await page.setContent(`<style>${reset}</style><div style="--mlearn-surface:card">
    <button style="--mlearn-surface:control">Allowed</button>
    <button>Button</button><span role="link">Link</span><div onclick="void 0">Press</div>
    <button aria-label="Quiet icon" style="--mlearn-surface:control;--mlearn-rest:quiet;background:transparent">${svg}</button>
    <button aria-label="Bare icon" style="--mlearn-surface:control;background:transparent">${svg}</button>
  </div>`);
  const examples = await page.locator('body').evaluate(missingSurfaces);
  const expectedExamples = [...['Button', 'Link', 'Press'].map(name => `gallery: ${name} missing surface`),
    'gallery: Bare icon needs visible control (got control)'];
  if (JSON.stringify(examples) !== JSON.stringify(expectedExamples))
    throw new Error(`Surface check examples: ${JSON.stringify(examples)}`);
  const pageErrors = [];
  page.on('pageerror', error => pageErrors.push(error.message));
  await page.goto(url);
  await page.getByTestId('gallery-ready').waitFor({ timeout: 60_000 });
  // Errors thrown from effects reach their boundary one commit later.
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
  await page.addStyleTag({ content: reset });
  failures.push(...await page.locator('body').evaluate(missingSurfaces));
  failures.push(...await page.locator('body').evaluate(emptyStages));
  const cards = await page.$$eval('[data-testid^="gallery-ok:"], [data-testid^="gallery-failed:"]', elements =>
    elements.map(element => ({ id: element.getAttribute('data-testid'), text: element.textContent ?? '' })));
  const rendered = new Set(cards.filter(card => card.id.startsWith('gallery-ok:')).map(card => card.id.slice('gallery-ok:'.length)));
  const failed = new Map();
  for (const card of cards.filter(card => card.id.startsWith('gallery-failed:'))) {
    const id = card.id.slice('gallery-failed:'.length);
    if (!failed.has(id)) failed.set(id, card.text.replace(/^Needs fixture/, '').trim());
  }
  for (const id of expected) {
    if (!rendered.has(id) && !failed.has(id)) failures.push(`missing: ${id} is exported but has no gallery card`);
  }
  for (const [id, message] of failed) failures.push(`crashed: ${id}: ${message}`);
  for (const message of pageErrors) failures.push(`page error: ${message}`);
  console.log(`ui-gallery: ${expected.length} exported components, ${rendered.size} rendering, ${failed.size} failing`);
} finally {
  await browser.close();
  server.close();
}
if (failures.length) {
  console.error(failures.join('\n'));
  process.exit(1);
}
