import type { Written } from '@mlearn/contracts';

// Letters beyond the Latin ones a text of the interface is written in, with the marks among them. General
// punctuation, arrows and pictures belong to either side and stay with the text around them.
const foreign = /[\u0370-\u1DFF\u1F00-\u1FFF\u2E80-\uABFF\uAC00-\uD7FF\uF900-\uFAFF\uFE30-\uFE4F\uFF00-\uFFEF\u{1B000}-\u{1B16F}\u{20000}-\u{3FFFF}]+/gu;
/** The parts of an interface text that quote the language being learned. Such a text is in English, so what is
 * written in other letters is a quotation; a quotation in Latin letters looks the same in every language. */
export function quotedParts(text: string): readonly { readonly text: string; readonly quoted: boolean }[] {
  const parts: { text: string; quoted: boolean }[] = [];
  let end = 0;
  for (const match of text.matchAll(foreign)) {
    if (match.index > end) parts.push({ text: text.slice(end, match.index), quoted: false });
    parts.push({ text: match[0], quoted: true });
    end = match.index + match[0].length;
  }
  if (end < text.length || !parts.length) parts.push({ text: text.slice(end), quoted: false });
  return parts;
}

/** The parts of a text, some of which are in a named writing. Their places are in UTF-8 bytes. */
export function writtenParts(text: string, written: readonly Written[]) {
  const bytes = new TextEncoder().encode(text);
  const cut = (from: number, to: number) => new TextDecoder().decode(bytes.subarray(from, to));
  const parts: { text: string; writing: string | null }[] = [];
  let end = 0;
  for (const { from, to, writing } of written) {
    if (from > end) parts.push({ text: cut(end, from), writing: null });
    parts.push({ text: cut(from, to), writing });
    end = to;
  }
  if (end < bytes.length) parts.push({ text: cut(end, bytes.length), writing: null });
  return parts;
}
