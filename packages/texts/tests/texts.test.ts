/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { resolve } from 'node:path';
import ts from 'typescript';
import { keysOf, problems, unlisted } from '../../../tools/texts/catalogue';
import * as format from '../src/format';
import { coverage, interfaceLanguage, languages, lengthened } from '../src/languages';
import { quote, text, worded, type Phrase } from '../src/texts';

/** What the compiler says about a few lines that use the catalogue. */
const complaints = (lines: string) => {
  const file = resolve('packages/texts/tests/written.ts');
  const options: ts.CompilerOptions = { strict: true, noEmit: true, skipLibCheck: true, target: ts.ScriptTarget.ES2022, module: ts.ModuleKind.ESNext,
    moduleResolution: ts.ModuleResolutionKind.Bundler, resolveJsonModule: true, types: [] };
  const host = ts.createCompilerHost(options);
  const { getSourceFile, fileExists } = host;
  host.fileExists = name => name === file || fileExists(name);
  host.getSourceFile = (name, target) => name === file
    ? ts.createSourceFile(name, `import { quote, text } from '../src/texts';\n${lines}`, target) : getSourceFile(name, target);
  const program = ts.createProgram([file], options, host);
  return ts.getPreEmitDiagnostics(program).map(found => `${found.file?.fileName.split('/').pop()}: ${ts.flattenDiagnosticMessageText(found.messageText, ' ')}`);
};

test('a wrong key, and a missing, extra or wrongly typed variable do not compile, and the same lines written right do', () => {
  assert.deepEqual(complaints(`text('dialog.close'); text('source.page', { page: 3 }); text('reading.hide', { reading: quote('はし', 'ja') });
    text('source.continue', { title: text('inspector.name') });`), []);
  for (const wrong of ["text('dialog.shut')", "text('source.page')", "text('source.page', {})", "text('source.page', { page: 3, of: 9 })",
    "text('source.page', { page: '3' })", "text('reading.hide', { reading: 'はし' })", "text('dialog.close', { page: 3 })"])
    assert.equal(complaints(wrong).length, 1, wrong);
});

const entries = { one: '{count:number} entry', other: '{count:number} entries' };
const russian = { one: '{count:number} запись', few: '{count:number} записи', many: '{count:number} записей', other: '{count:number} записи' };
test('the generator refuses a plural that lacks a form its language needs, and takes the whole one', () => {
  assert.deepEqual(problems({ 'knowledge.entries': entries }, { ru: { 'knowledge.entries': { text: russian, en: entries } } }), []);
  const { few: _, ...short } = russian;
  assert.deepEqual(problems({ 'knowledge.entries': entries }, { ru: { 'knowledge.entries': { text: short, en: entries } } }),
    ['ru.json: knowledge.entries needs the form "few" in ru.']);
  assert.match(problems({ 'knowledge.entries': { ...entries, few: 'x' } }, {})[0] ?? '', /has the form "few", which en does not use/);
});
test('the generator refuses a variable of an unknown type, a translation with other variables and one of an older text', () => {
  assert.match(problems({ 'watch.at': 'At {time:oclock}' }, {})[0] ?? '', /\{time:oclock\} is no variable/);
  assert.match(problems({ 'watch.at': 'At {at:time}' }, { de: { 'watch.at': { text: 'Um {time:time}', en: 'At {at:time}' } } })[0] ?? '', /other variables/);
  assert.match(problems({ 'watch.at': 'At {at:time}' }, { de: { 'watch.at': { text: 'Um {at:time}', en: 'From {at:time}' } } })[0] ?? '', /changed since/);
  assert.match(keysOf({ 'knowledge.entries': entries }), /'knowledge\.entries': \{ readonly count: Values\['number'\] \}/);
});

test('numbers, lists, plurals and moments follow the language of the interface', () => {
  assert.equal(format.number('en', 13108), '13,108');
  assert.equal(format.number('de', 13108), '13.108');
  assert.deepEqual([1, 3, 5].map(count => format.plural('ru', count)), ['one', 'few', 'many']);
  assert.equal(format.list('de', ['A', 'B']).map(part => part.value).join(''), 'A und B');
  assert.equal(worded('en', text('watch.textOnly', { missing: ['styling', 'positioning', 'effects'] })).text, 'Only the text and timing of these subtitles are shown, without styling, positioning and effects.');
  assert.deepEqual([format.language('en', 'ja'), format.language('de', 'ja'), format.language('en', 'not a code')], ['Japanese', 'Japanisch', 'not a code']);
  assert.deepEqual([format.tenths('en', 2), format.tenths('de', 1234.56)], ['2.0', '1234,6']);
  assert.deepEqual([845.2719, 1234].map(value => format.numeral('en', value)), ['845.2719', '1234']);
  assert.equal(worded('en', text('reader.words', { count: 1234 })).text, '1234 words');
  assert.equal(format.series('en', ['walk', 'run', 'go']).map(part => part.value).join(''), 'walk, run, go');
  assert.deepEqual([65_000, 3_725_000].map(ms => format.duration('en', ms)), ['1:05', '1:02:05']);
});

test('a text without a word of its own is written as the language that was asked for writes it, and a sentence that is missing is English as a whole', () => {
  const fr = (phrase: Phrase) => worded('fr', phrase).text.replaceAll('\u202f', ' ').replaceAll('\u00a0', ' ');
  assert.equal(fr(text('number.plain', { value: 147307 })), '147 307');
  assert.equal(fr(text('control.valued', { name: text('language.app'), value: text('action.cancel') })), 'Langue de l\'application: Annuler');
  assert.equal(fr(text('knowledge.wordsNotReady', { done: 1, all: 147307 })), 'Words need to be prepared · 1 of 147,307');
  // Two different words of ours are never the same word beside each other.
  assert.notEqual(fr(text('action.cancel')), fr(text('action.undo')));
});

test('a size is written with the unit as the language writes it, and has the digits it had', () => {
  const plain = (written: string) => written.replace(/[\u00a0\u202f]/gu, ' ');
  const MB = 1024 ** 2;
  assert.deepEqual((['en', 'de', 'fr', 'ru'] as const).map(language => plain(format.size(language, 2.5 * MB))), ['2.5 MB', '2,5 MB', '2,5 Mo', '2,5 МБ']);
  assert.deepEqual([2 * MB, 128 * MB, 1.25 * 1024 ** 3].map(bytes => format.size('en', bytes)), ['2 MB', '128 MB', '1.3 GB']);
  assert.deepEqual([2 * MB, 12.34 * MB].map(bytes => format.filesize('en', bytes)), ['2.0 MB', '12.3 MB']);
  assert.equal(plain(worded('fr', text('storage.ofLimit', { used: text('storage.size', { bytes: 2.5 * MB }), limit: text('storage.size', { bytes: 128 * MB }) })).text), '2,5 Mo sur 128 Mo');
});

test('a catalogue without its language, and a language without its catalogue, are refused', () => {
  assert.deepEqual(unlisted(['en.json', 'de.json'], ['en', 'de']), []);
  assert.deepEqual(unlisted(['en.json', 'de.json', 'zh.json'], ['en', 'de']), ['zh.json is no language of packages/texts/src/languages.ts.']);
  assert.deepEqual(unlisted(['en.json'], ['en', 'de']), ['The language de has no de.json.']);
});

test('a word beside a number follows the number, also where other numbers stand in the text', () => {
  const said = (phrase: Phrase) => worded('en', phrase).text;
  assert.deepEqual([1, 2].map(count => said(text('exchange.itemCount', { count }))), ['1 item', '2 items']);
  assert.deepEqual([1, 2].map(count => said(text('search.pagesWithoutText', { count }))), ['1 page without available recognition', '2 pages without available recognition']);
  assert.equal(said(text('search.blocksScanned', { done: 0, count: 1 })), '0 of 1 block scanned');
});
test('how long ago something was is told in days of the calendar where the learner is', () => {
  const ago = (at: string, now: string, zone: string) => format.ago('en', Date.parse(at), Date.parse(now), zone);
  // 22:00, and 8:00 the next morning.
  assert.equal(ago('2026-12-30T21:00Z', '2026-12-31T07:00Z', 'Europe/Berlin'), 'yesterday');
  // The same two moments are one day in Los Angeles.
  assert.equal(ago('2026-12-30T21:00Z', '2026-12-31T07:00Z', 'America/Los_Angeles'), 'today');
  // The clocks change in the night to 29 March 2026: 23 hours lie between the two noons, and 25 in October.
  assert.equal(ago('2026-03-28T11:00Z', '2026-03-29T10:00Z', 'Europe/Berlin'), 'yesterday');
  assert.equal(ago('2026-10-24T22:30Z', '2026-10-25T22:30Z', 'Europe/Berlin'), 'today');
  assert.deepEqual([3, 15, 400].map(days => format.ago('en', Date.UTC(2026, 11, 31, 12) - days * 86_400_000, Date.UTC(2026, 11, 31, 12), 'UTC')),
    ['3 days ago', '2 weeks ago', '13 months ago']);
});

const quoted = (said: Parameters<typeof worded>[1]) => worded('en', said).parts.filter(part => part.writing || part.given)
  .map(part => [part.text, part.writing ?? 'as it is']);
test('a quotation keeps its place and its writing, also inside another text, and a title from outside is told from the text', () => {
  const hide = text('reading.hide', { reading: quote('はし', 'ja') });
  assert.equal(worded('en', hide).text, 'Hide reading annotation: はし');
  assert.deepEqual(quoted(hide), [['はし', 'ja']]);
  assert.deepEqual(quoted(text('source.continue', { title: hide })), [['はし', 'ja']]);
  assert.deepEqual(quoted(text('source.continue', { title: 'Война и мир' })), [['Война и мир', 'as it is']]);
});
test('a text without a translation is in English, and the long language shows every text it knows', () => {
  assert.equal(worded('ru', text('dialog.close')).text, 'Закрыть');
  assert.equal(worded('ru', text('review.reveal')).text, 'Reveal');
  assert.equal(worded('xx-long', text('dialog.close')).text, '⟦Ćlöšé~~⟧');
  assert.equal(worded('xx-long', text('source.page', { page: 1200 })).text, '⟦Påĝé 1200~~⟧');
  assert.ok(lengthened('Reveal reading annotation').length >= 25 * 1.4);
  assert.equal(worded('xx-long', 'Not moved yet').text, 'Not moved yet');
});

test('the interface takes the chosen language, or the first of the system that has every text, or English', () => {
  const having = (...complete: string[]) => (language: string) => complete.includes(language);
  assert.equal(interfaceLanguage(null, ['fr-FR', 'en-GB'], having('en')), 'en');
  assert.equal(interfaceLanguage(null, ['fr-FR', 'en-GB'], having('en', 'fr')), 'fr');
  // The next language of a system comes before English.
  assert.equal(interfaceLanguage(null, ['ko-KR', 'fr', 'de-AT'], having('en', 'de')), 'de');
  // Who chooses a language gets it, however far it is.
  assert.equal(interfaceLanguage('ru', ['de-AT'], having('en', 'de')), 'ru');
  // One that an older or newer version had is no choice any more.
  assert.equal(interfaceLanguage('zh', ['ja-JP'], having('en', 'ja')), 'ja');
  // The made-up language is never taken from a system.
  assert.equal(interfaceLanguage(null, ['xx-long']), 'en');
});
test('a language says how many texts it has, and English has all', () => {
  const { all } = coverage('en');
  for (const language of languages) assert.ok(coverage(language).has <= all && coverage(language).all === all, language);
  assert.equal(coverage('en').has, all);
});
