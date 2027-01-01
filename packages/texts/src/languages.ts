import en from '../catalogue/en.json';
import de from '../catalogue/de.json';
import fr from '../catalogue/fr.json';
import ja from '../catalogue/ja.json';
import ru from '../catalogue/ru.json';
import { pieces, wordingOf, type Entry, type Plural, type Wording } from './pattern';

/** The languages the interface can be in. `xx-long` is made up: a text that was missed has no brackets in it, and a place
 * that is too narrow breaks. */
export const languages = ['en', 'de', 'fr', 'ja', 'ru', 'xx-long'] as const;
export type Language = typeof languages[number];
/** The language to write in: the one that was chosen, however much of it there is, or else the first of the system's that has
 * every text. A system that nobody asked never makes the app half English. */
export function interfaceLanguage(chosen: string | null | undefined, system: readonly string[],
  isComplete: (language: Language) => boolean = language => coverage(language).has === coverage(language).all): Language {
  const own = languages.find(language => language === chosen);
  if (own) return own;
  const wanted = system.map(tag => tag.split('-')[0]?.toLowerCase());
  return wanted.flatMap(tag => languages.find(language => language === tag && isComplete(language)) ?? [])[0] ?? 'en';
}
type Catalogue = Readonly<Record<string, Entry | undefined>>;
export const english: Catalogue = en;
/** The files Metro bundles have to be named one by one; the generator refuses one that is missing here. */
export const translated: Readonly<Record<Exclude<Language, 'en' | 'xx-long'>, Catalogue>> = { de, fr, ja, ru };

const accents: Readonly<Record<string, string>> = { a: 'å', c: 'ć', e: 'é', g: 'ĝ', h: 'ħ', i: 'ï', n: 'ñ', o: 'ö', s: 'š', u: 'ü', y: 'ý', A: 'Å', C: 'Ć', E: 'É', I: 'Ï', N: 'Ñ', O: 'Ö', S: 'Š', U: 'Ü' };
/** An English text as the long language has it: every letter that can has an accent, and it is about 40 % longer. */
export function lengthened(text: string): string {
  const letters = pieces(text).map(piece => typeof piece === 'string' ? piece : '').join('').length;
  const body = pieces(text).map(piece => typeof piece === 'string' ? piece.replace(/\p{L}/gu, letter => accents[letter] ?? letter)
    : `{${piece.name}:${piece.kind}}`).join('');
  return `⟦${body}${'~'.repeat(Math.max(1, Math.round(letters * 0.4)))}⟧`;
}
const long = (wording: Wording): Wording => typeof wording === 'string' ? lengthened(wording)
  : Object.fromEntries(Object.entries(wording).map(([category, form]) => [category, lengthened(form)])) as Plural;

/** The wording of a key, and the language it is in: English where a translation is missing. */
export function wordingIn(language: Language, key: string): { readonly wording: Wording; readonly language: Language } {
  const source = english[key];
  if (source === undefined) throw new Error(`The catalogue has no text ${key}.`);
  if (language === 'en') return { wording: wordingOf(source), language };
  if (language === 'xx-long') return { wording: long(wordingOf(source)), language };
  const own = translated[language][key];
  return own === undefined ? { wording: wordingOf(source), language: 'en' } : { wording: wordingOf(own), language };
}
/** How many texts of the interface a language has, and how many there are. */
export const coverage = (language: Language): { readonly has: number; readonly all: number } => {
  const all = Object.keys(english).length;
  return { has: language === 'en' || language === 'xx-long' ? all : Object.keys(translated[language]).length, all };
};
