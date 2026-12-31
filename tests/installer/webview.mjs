import assert from 'node:assert/strict';
import { once } from 'node:events';
import { readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { serve } from './https.mjs';
import { readCard } from './reader.mjs';

const [, , stage, port] = process.argv;
const catalog = await serve();
const deadline = AbortSignal.timeout(95000);
async function connect() {
  const exclude = stage === 'concurrent' ? await readFile('evidence/restart.id', 'utf8') : null;
  let last;
  while (!deadline.aborted) {
    try {
      const pages = await (await fetch(`http://127.0.0.1:${port}/json/list`, { signal: deadline })).json();
      const page = pages.find(p => p.id !== exclude && p.type === 'page' && /^https?:\/\/tauri\.localhost\//.test(p.url));
      if (page) {
        if (stage === 'restart') await writeFile('evidence/restart.id', page.id);
        const socket = new WebSocket(page.webSocketDebuggerUrl);
        await once(socket, 'open', { signal: deadline });
        return socket;
      }
      last = pages.map(p => p.url);
    } catch (error) {
      if (!(error instanceof TypeError)) throw error;
      last = error.cause;
    }
    await delay(200);
  }
  throw new Error(`No installed webview on ${port}: ${JSON.stringify(last)}`);
}
try {
  const socket = await connect();
  let id = 0;
  async function command(method, params) {
    socket.send(JSON.stringify({ id: ++id, method, params }));
    for (;;) {
      const [event] = await once(socket, 'message', { signal: deadline });
      const reply = JSON.parse(event.data);
      if (reply.id !== id) continue;
      if (reply.error) throw new Error(`${method}: ${reply.error.message}`);
      return reply.result;
    }
  }
  // The target URL changes before the initial blank renderer is replaced.
  // Observe only; never repeat an install or a capture when a context goes away.
  async function home() {
    let last;
    while (!deadline.aborted) {
      try {
        const { result } = await command('Runtime.evaluate', {
          expression: `({
            url: location.href, state: document.readyState, text: document.body?.innerText.slice(0, 300),
            ready: document.readyState === 'complete' && !!window.__TAURI_INTERNALS__ &&
              !!document.querySelector('[data-testid="home-open-read"]')?.getClientRects().length
          })`, returnByValue: true,
        });
        last = result.value;
        if (last?.ready) return;
      } catch (error) {
        if (!(error instanceof Error) || !/Execution context was destroyed|Cannot find context/.test(error.message)) throw error;
        last = error.message;
      }
      await delay(150);
    }
    throw new Error(`Home did not load: ${JSON.stringify(last)}`);
  }
  try {
    await command('Page.bringToFront', {});
    await home();
    console.log('Installed Home ready');
    const file = resolve('tests/fixtures/reader/continuity.txt');
    const result = await command('Runtime.evaluate', {
      expression: `(${readCard})(${JSON.stringify(file)})`, awaitPromise: true, returnByValue: true,
    });
    const found = result.result.value;
    assert.equal(found?.state, stage === 'first' ? 'saved' : 'reopened', JSON.stringify(result));
    if (stage === 'first') await writeFile('evidence/card.json', JSON.stringify(found.card));
    else assert.deepEqual(found.card, JSON.parse(await readFile('evidence/card.json', 'utf8')));
    console.log('Card', JSON.stringify(found.card));
    console.log(stage, found.state);
  } finally {
    try {
      const { data } = await command('Page.captureScreenshot', { format: 'png' });
      await writeFile(`evidence/${stage}.png`, Buffer.from(data, 'base64'));
    } finally {
      socket.close();
    }
  }
} finally {
  catalog.close();
}
