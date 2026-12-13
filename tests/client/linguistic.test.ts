import test from 'node:test';
import assert from 'node:assert/strict';
import { readingSegments, segmentContour } from '@mlearn/ui/reading-segments';

test('reading spans map original UTF-8 bytes without splitting non-BMP source or newlines', () => {
  const source = '日本😀\n語';
  const first = { start: 0, end: 6, text: 'にほん', attribution: 'Authored fixture' };
  const last = { start: 11, end: 14, text: 'ご', attribution: 'Authored fixture' };
  const segments = readingSegments(source, [first, last]);
  assert.deepEqual(segments, [
    { text: '日本', reading: first },
    { text: '😀\n' },
    { text: '語', reading: last },
  ]);
  assert.equal(segments.map(segment => segment.text).join(''), source);
});

test('a reading sits only over the part of the source it differs from', () => {
  const ending = { start: 0, end: 9, text: 'かわら', attribution: 'Authored fixture' };
  assert.deepEqual(readingSegments('変わら', [ending]), [
    { text: '変', reading: { ...ending, text: 'か' }, readingOf: 'かわら', readingOffset: 0 },
    { text: 'わら', readingOf: 'かわら', readingOffset: 1 },
  ]);
  const beginning = { start: 0, end: 6, text: 'おちゃ', attribution: 'Authored fixture' };
  assert.deepEqual(readingSegments('お茶', [beginning]), [
    { text: 'お', readingOf: 'おちゃ', readingOffset: 0 },
    { text: '茶', reading: { ...beginning, text: 'ちゃ' }, readingOf: 'おちゃ', readingOffset: 1 },
  ]);
  const same = { start: 0, end: 6, text: 'する', attribution: 'Authored fixture' };
  assert.deepEqual(readingSegments('する', [same]), [{ text: 'する', readingOf: 'する', readingOffset: 0 }]);
  const authored = { start: 0, end: 9, text: 'かわら', base: '変わら', attribution: 'Publisher ruby' };
  assert.deepEqual(readingSegments('変わら', [authored]), [{ text: '変わら', reading: authored }]);
});

test('a split reading keeps each piece of its pitch contour', () => {
  const contour = { id: 'c', reading: 'かわら', followingHeight: 0, label: 'Fixture', color: null, attribution: 'Fixture',
    units: [{ text: 'か', height: 0 }, { text: 'わ', height: 1 }, { text: 'ら', height: 1 }] };
  const [ruby, rest] = readingSegments('変わら', [{ start: 0, end: 9, text: 'かわら', attribution: 'Fixture' }]);
  assert.deepEqual(segmentContour(ruby, [contour]), { ...contour, reading: 'か', units: [contour.units[0]], followingHeight: null });
  assert.deepEqual(segmentContour(rest, [contour]), { ...contour, reading: 'わら', units: contour.units.slice(1) });
  assert.equal(segmentContour({ text: 'かわら' }, [contour]), contour);
  assert.equal(segmentContour({ text: 'かわら' }, [contour, { ...contour, id: 'other' }]), undefined);
});

test('absent or inapplicable readings never discard original source', () => {
  const source = '𠮷野家\n';
  assert.deepEqual(readingSegments(source, []), [{ text: source }]);
  assert.deepEqual(readingSegments(source, [
    { start: 1, end: 4, text: 'wrong boundary', attribution: 'Authored fixture' },
  ]), [{ text: source }]);
});
