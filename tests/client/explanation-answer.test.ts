import test from 'node:test';
import assert from 'node:assert/strict';
import { text } from '../../packages/texts/src/texts';
import { answerRegions, contextParts, provenance } from '../../apps/client/src/features/explanation/answer';

test('a labelled answer splits into Translation, Explanation and Grammar regions', () => {
  const answer = [
    '**Translation:** It doesn\'t concern you, does it?',
    '',
    '## Explanation',
    'Here 関係 means "connection".',
    'The phrase tells someone it is none of their business.',
    'MAIN GRAMMAR POINTS:',
    '- に (particle): marks what the relation applies to.',
    '  It points at お前.',
    '- 関係ない — "has no relation".',
  ].join('\n');
  assert.deepEqual(answerRegions(answer), {
    translation: 'It doesn\'t concern you, does it?',
    explanation: 'Here 関係 means "connection".\nThe phrase tells someone it is none of their business.',
    grammar: [
      { point: 'に (particle)', note: 'marks what the relation applies to. It points at お前.' },
      { point: '関係ない', note: '"has no relation".' },
    ],
  });
});

test('an unlabelled answer is the explanation, and a heading-like sentence stays text', () => {
  assert.deepEqual(answerRegions('Children walked home.'),
    { translation: '', explanation: 'Children walked home.', grammar: [] });
  assert.deepEqual(answerRegions('Explanation of the word follows.\nGrammar is simple here.'),
    { translation: '', explanation: 'Explanation of the word follows.\nGrammar is simple here.', grammar: [] });
});

test('a grammar point needs a short form and a note, and their number is bounded', () => {
  const grammar = (...lines: string[]) => answerRegions(['Explanation: Here it is.', 'Grammar:', ...lines].join('\n')).grammar;
  assert.deepEqual(grammar('None.'), []);
  assert.deepEqual(grammar('- 「に」'), []);
  assert.deepEqual(grammar(`- ${'long '.repeat(30)}: note`), []);
  assert.deepEqual(grammar('- 「に」: marks the target.'), [{ point: '「に」', note: 'marks the target.' }]);
  assert.deepEqual(grammar('**「に」**', 'Marks the target.'), [{ point: '「に」', note: 'Marks the target.' }]);
  assert.equal(grammar(...Array.from({ length: 40 }, (_, index) => `- form ${index}: note`)).length, 12);
});

test('the context splits around the selection by UTF-8 byte offsets', () => {
  // 「お前に」 is 9 bytes; 関係 is the next 6.
  assert.deepEqual(contextParts('お前に関係ないだろ', 9, 15), { before: 'お前に', selected: '関係', after: 'ないだろ' });
  assert.deepEqual(contextParts('Children walked home.', 0, 8), { before: '', selected: 'Children', after: ' walked home.' });
});

test('provenance says where the answer was generated without naming the provider', () => {
  assert.deepEqual(provenance('https://api.example.com/v1'), text('explanation.byCloud'));
  assert.deepEqual(provenance('http://127.0.0.1:11434/v1'), text('explanation.byDevice'));
  assert.deepEqual(provenance('http://localhost:8080'), text('explanation.byDevice'));
  assert.deepEqual(provenance('http://[::1]:8080'), text('explanation.byDevice'));
  assert.deepEqual(provenance('not a url'), text('explanation.byAi'));
  assert.deepEqual(provenance(null), text('explanation.byAi'));
});
