import type { WritingTag, Written } from '@mlearn/contracts';
import * as format from './format';
import type { Texts } from './keys.generated';
import { wordingIn, type Language } from './languages';
import { counted, pieces, type Kind } from './pattern';

export { endonym, systemLanguages } from './format';
export { coverage, interfaceLanguage, languages, lengthened, type Language } from './languages';
export type { Texts } from './keys.generated';

/** Something said in a language that is learned, inside a text of the interface. Without a writing nothing is claimed. */
export interface Quote { readonly text: string; readonly writing: WritingTag | null }
export const quote = (text: string, writing: WritingTag | null): Quote => ({ text, writing });

/** What the catalogue calls a type of variable, in TypeScript. Moments are ms since 1970, lengths of time ms. */
export interface Values {
  text: string | Phrase; number: number; numeral: number; percent: number; bytes: number; duration: number; date: number; datetime: number;
  time: number; month: number; ago: number; list: readonly (string | Phrase)[]; quote: Quote;
}
export type Key = keyof Texts;
type Variables = Readonly<Record<string, Values[Kind]>>;
/** A text that is not worded yet. It is plain data, so it can wait in a state, in a failure or on its way to a web view, and
 * is worded where it is drawn. Only `text` makes one. */
export interface Phrase { readonly phrase: Key; readonly vars?: Variables }
type Given<K extends Key> = Record<never, never> extends Texts[K] ? [] : [vars: Texts[K]];
export function text<K extends Key>(phrase: K, ...[vars]: Given<K>): Phrase {
  return vars ? { phrase, vars: vars as Variables } : { phrase };
}
/** What a component draws: a phrase, or words that no catalogue holds, such as a title or a name. */
export type Said = Phrase | string;
export const isPhrase = (value: unknown): value is Phrase => typeof value === 'object' && value !== null && 'phrase' in value;

/** A text in words, and which stretches of it quote a language that is learned, in UTF-8 bytes. */
export interface Worded { readonly text: string; readonly written: readonly Written[] }
type Part = { readonly text: string; readonly writing: WritingTag | null };
const plain = (words: string): readonly Part[] => [{ text: words, writing: null }];

function value(language: Language, kind: Kind, given: Values[Kind] | undefined, now: number): readonly Part[] {
  const item = (entry: string | Phrase) => typeof entry === 'string' ? plain(entry) : parts(language, entry, now);
  switch (kind) {
    case 'text': return item(given as Values['text']);
    case 'quote': return [given as Quote];
    case 'list': {
      const items = given as Values['list'];
      let at = 0;
      return format.list(language, items.map(() => 'x')).flatMap(part => part.type === 'element' ? item(items[at++]!) : plain(part.value));
    }
    case 'ago': return plain(format.ago(language, given as number, now));
    default: return plain(format[kind](language, given as number));
  }
}
function parts(asked: Language, { phrase, vars = {} }: Phrase, now: number): readonly Part[] {
  const { wording, language } = wordingIn(asked, phrase);
  const form = typeof wording === 'string' ? wording : wording[format.plural(language, vars[counted(wording)] as number)] ?? wording.other;
  return pieces(form).flatMap(piece => typeof piece === 'string' ? plain(piece) : value(language, piece.kind, vars[piece.name], now));
}

const size = (words: string) => new TextEncoder().encode(words).length;
/** The one interpreter of a phrase. A string is already in words. */
export function worded(language: Language, given: Said, now = Date.now()): Worded {
  if (typeof given === 'string') return { text: given, written: [] };
  const all = parts(language, given, now);
  const written: Written[] = [];
  let at = 0;
  for (const part of all) {
    const to = at + size(part.text);
    if (part.writing && to > at) written.push({ from: at, to, writing: part.writing });
    at = to;
  }
  return { text: all.map(part => part.text).join(''), written };
}
