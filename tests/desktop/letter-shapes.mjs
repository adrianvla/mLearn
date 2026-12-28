// Draws the page of tests/shapes in the real Linux app and takes its picture through WebKit WebDriver.
//   node tests/desktop/letter-shapes.mjs <picture.png>
import assert from 'node:assert/strict';
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { writeFile } from 'node:fs/promises';
import path from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { rpc } from './webdriver.mjs';

const driver = spawn('tauri-driver', ['--port', '4444'], { stdio: 'inherit' });
let session;
try {
  const started = Date.now();
  while (!session) {
    try {
      const result = await rpc('POST', '/session', { capabilities: { alwaysMatch: { 'tauri:options': { application: path.resolve('target/debug/mlearn-desktop') } } } });
      session = result.sessionId;
    } catch (error) {
      // The driver opens its port a moment after it was started.
      if (error.cause?.cause?.code !== 'ECONNREFUSED' || Date.now() - started > 15_000) throw error;
      await delay(200);
    }
  }
  // The driver answers this once the new page is loaded, so what follows never asks the page before it.
  const start = await rpc('GET', `/session/${session}/url`);
  await rpc('POST', `/session/${session}/url`, { url: new URL('/letter-shapes?fonts=noto&check=1', start).href });
  const states = await rpc('POST', `/session/${session}/execute/async`, { args: [], script: `
    const done = arguments[arguments.length - 1];
    const look = () => {
      const ready = document.querySelector('[data-testid="letter-shapes-ready"]');
      if (!ready) return false;
      watch.disconnect(); clearTimeout(timer);
      requestAnimationFrame(() => requestAnimationFrame(() => done(ready.textContent)));
      return true;
    };
    const watch = new MutationObserver(look), timer = setTimeout(() => { watch.disconnect(); done('not drawn: ' + document.body.innerText); }, 25000);
    if (!look()) watch.observe(document, { subtree: true, childList: true });` });
  console.log(`The app says: ${states}`);
  assert.doesNotMatch(states, /not drawn/);
  await writeFile(process.argv[2], Buffer.from(await rpc('GET', `/session/${session}/screenshot`), 'base64'));
} finally {
  if (session) await rpc('DELETE', `/session/${session}`).catch(error => console.error(error));
  driver.kill('SIGTERM');
  await once(driver, 'exit');
}
