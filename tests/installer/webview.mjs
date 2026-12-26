import assert from 'node:assert/strict';
import { once } from 'node:events';
import { readFile, writeFile } from 'node:fs/promises';
import { resolve } from 'node:path';
import { setTimeout as delay } from 'node:timers/promises';
import { startCatalog } from '../../tools/catalog-server.mjs';
import { readCard } from './reader.mjs';

const [, , stage, port] = process.argv;
const catalog = await startCatalog(resolve('fixture/catalog'));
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
      assert.ifError(reply.error);
      return reply.result;
    }
  }
  try {
    const file = resolve('tests/fixtures/reader/continuity.txt');
    const result = await command('Runtime.evaluate', {
      expression: `(${readCard})(${JSON.stringify(file)})`, awaitPromise: true, returnByValue: true,
    });
    assert.equal(result.result.value, stage === 'first' ? 'saved' : 'reopened', JSON.stringify(result));
    console.log(stage, result.result.value);
  } finally {
    const { data } = await command('Page.captureScreenshot', { format: 'png' });
    await writeFile(`evidence/${stage}.png`, Buffer.from(data, 'base64'));
    socket.close();
  }
} finally {
  catalog.close();
}
