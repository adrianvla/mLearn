import type { WritingTag } from '@mlearn/contracts';
import * as format from './format';
import type { Texts } from './keys.generated';
import { wordingIn, type Language } from './languages';
import { counted, pieces, type Kind, type Wording } from './pattern';

export { endonym, isOtherLanguage, systemLanguages } from './format';
export { coverage, interfaceLanguage, languages, lengthened, type Language } from './languages';
export { prompt, type Prompt } from './prompt';
export type { Texts } from './keys.generated';

/** Something said in a language that is learned, inside a text of the interface. Without a writing nothing is claimed. */
export interface Quote { readonly text: string; readonly writing: WritingTag | null }
export const quote = (text: string, writing: WritingTag | null): Quote => ({ text, writing });

/** What the catalogue calls a type of variable, in TypeScript. Moments are ms since 1970, lengths of time ms, sizes bytes. */
export interface Values {
  text: string | Phrase; number: number; plural: number; numeral: number; tenths: number; hundredths: number; percent: number; size: number; filesize: number; duration: number; date: number; datetime: number;
  time: number; clock: number; day: number; month: number; ago: number; list: readonly (string | Phrase)[]; series: readonly (string | Phrase)[]; facts: readonly (string | Phrase)[]; language: string; quote: Quote;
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

/** A stretch of a text in words. `writing`: it quotes that language. `given`: it came in as it is, such as a title, so nobody
 * has said which language it is in. `english`: the language that was asked for does not have this text. */
export interface Part { readonly text: string; readonly writing: WritingTag | null; readonly given?: true; readonly english?: true }
export interface Worded { readonly text: string; readonly parts: readonly Part[] }
const plain = (words: string): readonly Part[] => [{ text: words, writing: null }];
const given = (words: string): readonly Part[] => [{ text: words, writing: null, given: true }];

function value(language: Language, kind: Kind, filled: Values[Kind] | undefined, now: number): readonly Part[] {
  const item = (entry: string | Phrase) => typeof entry === 'string' ? given(entry) : parts(language, entry, now);
  switch (kind) {
    case 'text': return item(filled as Values['text']);
    case 'quote': return [filled as Quote];
    case 'list': case 'series': {
      const items = filled as Values['list'];
      let at = 0;
      return format[kind](language, items.map(() => 'x')).flatMap(part => part.type === 'element' ? item(items[at++]!) : plain(part.value));
    }
    case 'facts': return (filled as Values['facts']).flatMap((fact, at) => at ? [...plain(' · '), ...item(fact)] : item(fact));
    case 'plural': return [];
    case 'language': return plain(format.language(language, filled as string));
    case 'ago': return plain(format.ago(language, filled as number, now));
    default: return plain(format[kind](language, filled as number));
  }
}
/** "{at:date}" or "{name:text}: {value:text}" says nothing by itself, so nobody has to translate it. */
const hasWords = (wording: Wording) => (typeof wording === 'string' ? [wording] : Object.values(wording))
  .some(form => pieces(form).some(piece => typeof piece === 'string' && /\p{L}/u.test(piece)));
function parts(asked: Language, { phrase, vars = {} }: Phrase, now: number): readonly Part[] {
  const { wording, language: found } = wordingIn(asked, phrase);
  // A sentence that is missing is English as a whole, with its numbers: half of one would be worse.
  const language = hasWords(wording) ? found : asked;
  const form = typeof wording === 'string' ? wording : wording[format.plural(language, vars[counted(wording)] as number)] ?? wording.other;
  const all = pieces(form).flatMap(piece => typeof piece === 'string' ? plain(piece) : value(language, piece.kind, vars[piece.name], now));
  return language === asked ? all : all.map(part => part.writing || part.given ? part : { ...part, english: true });
}

/** The one interpreter of a phrase. A string is already in words. */
export function worded(language: Language, said: Said, now = Date.now()): Worded {
  const all = typeof said === 'string' ? given(said) : parts(language, said, now);
  return { text: all.map(part => part.text).join(''), parts: all };
}
