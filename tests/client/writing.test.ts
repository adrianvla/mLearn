import { test } from 'node:test';
import assert from 'node:assert/strict';
import { quotedParts, splitsWord, writtenParts } from '../../packages/ui/src/primitives/writingParts';
import { desktopWritingFont, likelyWriting } from '../../apps/client/src/host/writingFont';

const quoted = (text: string) => {
  const parts = quotedParts(text);
  assert.equal(parts.map(part => part.text).join(''), text);
  return parts.filter(part => part.quoted).map(part => part.text);
};

test('what an English sentence quotes in other letters is found, and nothing of the sentence itself', () => {
  assert.deepEqual(quoted('Open saved 直す · “café” … 12 → naïve'), ['直す']);
  assert.deepEqual(quoted('In 「骨が折れる。」 the verb 折れる is intransitive.'), ['「骨が折れる。」', '折れる']);
  assert.deepEqual(quoted('한국어 and русский and ελληνικά'), ['한국어', 'русский', 'ελληνικά']);
  assert.deepEqual(quoted('𠮟る'), ['𠮟る']);
  assert.deepEqual(quoted('Known? 100% – done'), []);
  assert.deepEqual(quoted(''), []);
});

test('a text says which of its stretches are in a writing, in bytes', () => {
  const answer = 'はし\nbridge';
  assert.deepEqual(writtenParts(answer, [{ from: 0, to: 6, writing: 'ja' }]),
    [{ text: 'はし', writing: 'ja' }, { text: '\nbridge', writing: null }]);
  assert.deepEqual(writtenParts('é 直', [{ from: 3, to: 6, writing: 'zh-Hant' }]),
    [{ text: 'é ', writing: null }, { text: '直', writing: 'zh-Hant' }]);
});

test('a font of the system goes before the generic family that would take any font, and never before one that was chosen', () => {
  const font = desktopWritingFont({ state: 'font', family: 'Example "Sans"', serif: null });
  assert.ok(font.state === 'drawn' && font.family);
  assert.equal(font.family('"Helvetica Neue", Arial, sans-serif'), '"Helvetica Neue", Arial, "Example \\"Sans\\"", sans-serif');
  assert.equal(font.family('serif'), 'serif, "Example \\"Sans\\""');
  const both = desktopWritingFont({ state: 'font', family: 'Example Sans', serif: 'Example Serif' });
  assert.ok(both.state === 'drawn' && both.family);
  assert.deepEqual(['serif', 'sans-serif', 'Georgia, serif'].map(both.family),
    ['serif, "Example Serif"', 'sans-serif, "Example Sans"', 'Georgia, "Example Serif", serif']);
  assert.deepEqual(desktopWritingFont({ state: 'by_language' }), { state: 'drawn' });
  assert.deepEqual(desktopWritingFont({ state: 'missing' }), { state: 'missing' });
});

test('a font is looked for by the likeliest script and region, and a private name stops nothing', () => {
  const parts = (tag: string) => { const { language, script, region } = likelyWriting(tag); return [language, script, region]; };
  assert.deepEqual(['zh-Hans', 'zh-Hant', 'ja'].map(parts), [['zh', 'Hans', 'CN'], ['zh', 'Hant', 'TW'], ['ja', 'Jpan', 'JP']]);
  assert.deepEqual(likelyWriting('x-tide'), { tag: 'x-tide', language: 'x', script: null, region: null });
});

test('a line that ends inside a word is told from one that ends where its writing allows it', () => {
  for (const [line, next] of [['Straßenbahn', 'haltestelle'], ['Достопримеча', 'тельность'], ['საქართ', 'ველო'], ['Kindergarten', 'è']]) assert.equal(splitsWord(line!, next!), true, line);
  for (const [line, next] of [['tram ', 'stop'], ['Bus-', 'haltestelle'], ['東京都特別', '区交通'], ['スーパ', 'ー'], ['สถานี', 'รถไฟ'], ['word.', ''], ['3', '4']])
    assert.equal(splitsWord(line!, next!), false, line);
});
