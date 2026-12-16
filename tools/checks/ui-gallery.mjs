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
try {
  const page = await browser.newPage({ viewport: { width: 1280, height: 900 } });
  const pageErrors = [];
  page.on('pageerror', error => pageErrors.push(error.message));
  await page.goto(url);
  await page.getByTestId('gallery-ready').waitFor({ timeout: 60_000 });
  // Errors thrown from effects reach their boundary one commit later.
  await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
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
