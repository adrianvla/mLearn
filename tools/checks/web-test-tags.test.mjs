import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import path from 'node:path';
import ts from 'typescript';
import { selection } from '../affected-tests.mjs';

const map = JSON.parse(readFileSync('tests/web/affected.json', 'utf8'));
const selectors = ['@nonblocking', '@corpus'];
// Milestone Review journeys also carry their milestone (@m18); like the selectors it is not a surface.
const selector = tag => selectors.includes(tag) || /^@m\d{2}$/.test(tag);
const known = new Set([...Object.values(map).flat().filter(tag => tag !== '*'), ...selectors]);

/** Every literal text a test title can take: strings, template text and both conditional branches. */
function titleTexts(node) {
  if (ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) return [node.text];
  if (ts.isTemplateExpression(node)) return [node.head.text + node.templateSpans.map(span => span.literal.text).join('')];
  if (ts.isConditionalExpression(node)) return [...titleTexts(node.whenTrue), ...titleTexts(node.whenFalse)];
  if (ts.isParenthesizedExpression(node)) return titleTexts(node.expression);
  return [null];
}

function testTitles(file, text) {
  const source = ts.createSourceFile(file, text, ts.ScriptTarget.Latest, true, ts.ScriptKind.TS);
  const titles = [];
  const visit = node => {
    if (ts.isCallExpression(node) && node.expression.getText(source) === 'test' && node.arguments[0])
      for (const title of titleTexts(node.arguments[0]))
        titles.push({ title, line: source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1 });
    ts.forEachChild(node, visit);
  };
  visit(source);
  return titles;
}

const tagsOf = title => title?.match(/(?<=\s)@[a-z][a-z0-9-]*/g) ?? [];
const unknown = title => tagsOf(title).find(tag => !selector(tag) && !known.has(tag));
const problem = title => title === null ? 'title is not a literal'
  : !tagsOf(title).some(tag => !selector(tag)) ? 'no surface tag'
  : unknown(title) ? `unknown tag ${unknown(title)}` : null;

test('title tags are recognized in literal, template and conditional titles', () => {
  const [tagged, conditional, untagged] = [
    "test('opens the source @reader @inspector', () => {});",
    "test(wide ? 'wide layout @reader' : `narrow ${width} layout @reader`, () => {});",
    "test('opens the source', () => {});",
  ].map(text => testTitles('example.spec.ts', text));
  assert.deepEqual(tagged.map(row => problem(row.title)), [null]);
  assert.deepEqual(conditional.map(row => problem(row.title)), [null, null]);
  assert.deepEqual(untagged.map(row => problem(row.title)), ['no surface tag']);
  assert.equal(problem('stale @unknown'), 'unknown tag @unknown');
  assert.deepEqual(tagsOf('journey @m19 @reader'), ['@m19', '@reader']);
  assert.equal(problem('milestone journey @reader @m12'), null);
  assert.equal(problem('milestone alone @m12'), 'no surface tag');
  assert.equal(problem('not a milestone @reader @m1x'), 'unknown tag @m1x');
  assert.equal(problem('milestone journey @m12 @review'), null);
  assert.equal(problem('versioned @reader2 @review'), 'unknown tag @reader2');
});

test('every web test carries known surface tags and every mapped tag selects a test', () => {
  const files = readdirSync('tests/web', { recursive: true }).filter(file => String(file).endsWith('.spec.ts'));
  const used = new Set();
  const failures = [];
  for (const file of files) {
    const full = path.join('tests/web', String(file));
    for (const { title, line } of testTitles(full, readFileSync(full, 'utf8'))) {
      const issue = problem(title);
      if (issue) failures.push(`${full}:${line} ${issue}`);
      for (const tag of tagsOf(title)) used.add(tag);
    }
  }
  assert.deepEqual(failures, []);
  assert.deepEqual([...known].filter(tag => !selector(tag) && !used.has(tag)), []);
});

test('affected selection maps features to their tags and shared owners to everything', () => {
  assert.deepEqual(selection(['apps/client/src/features/reader/ReaderChrome.tsx']), { tags: ['@reader'], specs: [] });
  assert.deepEqual(selection(['packages/ui/src/Button.tsx']), { all: true });
  assert.deepEqual(selection(['crates/new-owner/src/lib.rs']), { all: true });
  assert.deepEqual(selection(['docs/product/BACKLOG.md']), { tags: [], specs: [] });
  assert.deepEqual(selection(['tests/web/reader.spec.ts']), { tags: [], specs: ['tests/web/reader.spec.ts'] });
});
