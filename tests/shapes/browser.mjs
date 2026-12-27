// Takes a picture of a page in an installed Chrome or Edge, without a window.
//   node tests/shapes/browser.mjs <url | references:noto> <picture.png>
// `references:` draws only the known fonts of a system, for an app that cannot name them itself.
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync } from 'node:fs';
import { mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

const [source, picture] = process.argv.slice(2);
const browsers = [process.env.SHAPES_BROWSER, 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe', '/usr/bin/google-chrome'];
const browser = browsers.find(file => file && existsSync(file));
if (!browser || !picture) throw new Error(browser ? 'Expected a page and a picture' : 'No Chrome or Edge is installed');
const folder = await mkdtemp(path.join(tmpdir(), 'letter-shapes-'));
try {
  let url = source;
  if (source.startsWith('references:')) {
    const { characters, fonts } = JSON.parse(readFileSync(new URL('shapes.json', import.meta.url), 'utf8'));
    const { plain, serif } = fonts[source.slice('references:'.length)];
    const frame = (color, families, style) => `<div style="border:3px solid ${color}">${families.map(([, family]) =>
      `<p style="font-family:'${family}';${style}">${[...characters].map(letter => `<span>${letter}</span>`).join('')}</p>`).join('')}</div>`;
    const page = path.join(folder, 'references.html');
    await writeFile(page, `<!doctype html><meta charset="utf-8"><style>body{margin:8px;display:flex;align-items:start;gap:8px;background:#fff;color:#111}
      p{display:flex;margin:0;font-size:16px}span{width:22px;height:22px;line-height:22px;text-align:center;overflow:hidden}</style>${
      frame('#0000ff', [...plain, ...serif], '')}${frame('#ff8800', plain, 'font-weight:600')}${
      frame('#00ccff', [...plain, ...serif], 'font-weight:500;font-size:18px')}`);
    url = pathToFileURL(page).href;
  }
  // Virtual time runs until the page has nothing left to do, and then the picture is taken.
  execFileSync(browser, ['--headless=new', '--disable-gpu', '--hide-scrollbars', '--no-first-run', '--window-size=900,700',
    '--force-device-scale-factor=3', '--virtual-time-budget=20000', `--user-data-dir=${path.join(folder, 'profile')}`,
    `--screenshot=${path.resolve(picture)}`, url], { stdio: 'inherit', timeout: 120_000 });
  if (!existsSync(picture)) throw new Error('The browser took no picture');
} finally { await rm(folder, { recursive: true, force: true, maxRetries: 5 }); }
