import { test } from 'node:test';
import assert from 'node:assert/strict';
import ts from 'typescript';
import { drawnValues } from './drawn.mjs';

const start = `interface Phrase { readonly phrase: string } type Said = Phrase | string;
declare namespace JSX { interface Element {} interface IntrinsicElements { text: { children?: unknown } } }
declare function text(key: string, values: { readonly kind: Said }): Phrase;
declare const job: { readonly state: 'pending' | 'complete'; readonly title: string; readonly failed?: boolean };
declare const words: Record<'pending' | 'complete', Phrase>;`;
function found(line) {
  const source = ts.createSourceFile('a.tsx', start + '\n' + line, ts.ScriptTarget.Latest, true);
  const host = { ...ts.createCompilerHost({}), getSourceFile: name => name === 'a.tsx' ? source : undefined };
  return drawnValues(ts.createProgram(['a.tsx'], { jsx: ts.JsxEmit.Preserve, noLib: true, strict: true }, host), name => name === 'a.tsx').map(one => one.line);
}
test('a value of an enum that a person would read is found, also in other letters', () => {
  for (const line of ['const a = <text>{job.state}</text>;', "const a = text('line', { kind: job.state });", 'const a = <text>{job.title} · {job.state}</text>;'])
    assert.deepEqual([...new Set(found(line))], [6], line);
});
test('its phrase, a name and what is only compared are not', () => {
  for (const line of ['const a = <text>{words[job.state]}</text>;', 'const a = <text>{job.title}</text>;', "const a = <text>{job.state === 'pending' ? job.title : null}</text>;", "const a = text('line', { kind: job.title });"])
    assert.deepEqual(found(line), [], line);
});
