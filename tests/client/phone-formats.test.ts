/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import vm from 'node:vm';
import { build } from 'esbuild';

test('a phone without plural rules, lists and relative times writes them in every language of the interface', async () => {
  const bundle = await build({ stdin: { loader: 'ts', resolveDir: resolve('.'), contents: `
      import './apps/client/src/host/formats.native';
      import * as format from './packages/texts/src/format';
      import { languages } from './packages/texts/src/languages';
      globalThis.result = { russian: [1, 3, 5, 21].map(count => format.plural('ru', count)), german: format.list('de', ['A', 'B', 'C']).map(part => part.value).join(''),
        yesterday: languages.map(language => format.ago(language, Date.UTC(2026, 11, 30, 12), Date.UTC(2026, 11, 31, 12), 'UTC')), names: ['de', 'ja', 'ru'].map(format.endonym) };` },
    bundle: true, write: false, format: 'iife', platform: 'neutral', mainFields: ['module', 'main'] });
  // The engine of the phones: only numbers and dates.
  const context = vm.createContext({ Intl: { NumberFormat: Intl.NumberFormat, DateTimeFormat: Intl.DateTimeFormat } });
  vm.runInContext('Intl = Object.assign({}, Intl); globalThis.Intl = Intl;', context);
  vm.runInContext(bundle.outputFiles[0]!.text, context);
  assert.deepEqual(JSON.parse(JSON.stringify(context.result)), { russian: ['one', 'few', 'many', 'one'], german: 'A, B und C',
    yesterday: ['yesterday', 'gestern', 'hier', '昨日', 'вчера', 'yesterday'], names: ['Deutsch', '日本語', 'русский'] });
});
