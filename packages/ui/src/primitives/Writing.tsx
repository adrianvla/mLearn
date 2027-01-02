import { useContext, useMemo, useSyncExternalStore } from 'react';
import { Platform } from 'react-native';
import { createPageContext } from './pageContext';
import { quotedParts } from './writingParts';

/** What this device has for a writing. `family` gives the font that draws it, where naming the language is not enough. */
export type WritingFont =
  | { readonly state: 'drawn'; readonly family?: (base: string) => string }
  /** The system has no font for it, or cannot say whether it has one, so its letters may have another shape. */
  | { readonly state: 'missing' }
  | { readonly state: 'pending' };
export type FindWritingFont = (tag: string) => WritingFont | Promise<WritingFont>;

const drawn: WritingFont = { state: 'drawn' };
const pending: WritingFont = { state: 'pending' };
const missing: WritingFont = { state: 'missing' };
let find: FindWritingFont = () => drawn;
let found = new Map<string, WritingFont>();
const listeners = new Set<() => void>();

/** The host says how it finds the fonts of its system. A browser picks them by the language alone. */
export function findWritingFontsWith(finder: FindWritingFont) {
  find = finder;
  found = new Map();
}

function fontOf(tag: string): WritingFont {
  const known = found.get(tag);
  if (known) return known;
  const asked = find(tag);
  if (!(asked instanceof Promise)) { found.set(tag, asked); return asked; }
  found.set(tag, pending);
  const settle = (font: WritingFont) => { found.set(tag, font); listeners.forEach(changed => { changed(); }); };
  asked.then(settle, () => { settle(missing); });
  return pending;
}
const subscribe = (changed: () => void) => { listeners.add(changed); return () => { listeners.delete(changed); }; };

/** The writing of the language a screen is about, a tag its package named. */
export const WritingScope = createPageContext<string | null>(null);
/** `true`: the text is in the language of its screen. A tag: in that writing. Otherwise nothing is claimed. */
export type InWriting = boolean | string | null;

export function useWritingTag(writing: InWriting | undefined): string | null {
  const scope = useContext(WritingScope);
  return writing === true ? scope : writing || null;
}
export function useWritingFont(tag: string | null): WritingFont {
  return useSyncExternalStore(subscribe, () => tag ? fontOf(tag) : drawn, () => drawn);
}

/** Whether a text has letters that look different from language to language. */
export const hasQuotedLetters = (text: string) => quotedParts(text).some(part => part.quoted);

/** Whether this device may draw any of these writings in the shapes of another language. */
export function useMissingFont(tags: readonly (string | null)[]): boolean {
  return useSyncExternalStore(subscribe, () => tags.some(tag => tag !== null && fontOf(tag).state === 'missing'), () => false);
}

type Type = { readonly fontFamily: string; readonly _web: { readonly fontFamily: string } };
const web = Platform.OS === 'web';
/** What a text needs so that the system draws it in the letter shapes of its writing. */
export interface Shapes {
  /** The language of the text, for the element that holds it. */
  readonly named: { readonly lang?: string; readonly accessibilityLanguage?: string };
  /** Goes behind the style of a text role, whose size and weight stay. */
  readonly font: (type: Type) => { readonly fontFamily: string } | null;
}
/** Says of an element which language its text is in. */
export const inLanguage = (tag: string): Shapes['named'] => web ? { lang: tag } : { accessibilityLanguage: tag };
export function useShapes(writing: InWriting | undefined): Shapes {
  const tag = useWritingTag(writing);
  const font = useWritingFont(tag);
  if (!tag) return plain;
  const family = font.state === 'drawn' ? font.family : undefined;
  return { named: inLanguage(tag),
    font: type => family ? { fontFamily: family(web ? type._web.fontFamily : type.fontFamily) } : null };
}
const plain: Shapes = { named: {}, font: () => null };

/** The same for a document, a canvas or another page of its own, which gets plain values. */
export interface DocumentWriting { readonly lang?: string; readonly serif: string; readonly sans: string; readonly theme: string }
export function useDocumentWriting(writing: InWriting | undefined, themeFamily: string): DocumentWriting {
  const tag = useWritingTag(writing);
  const font = useWritingFont(tag);
  // A document is always a web page, also on a phone, and a page only needs the language there.
  const family = web && font.state === 'drawn' && font.family ? font.family : (base: string) => base;
  return { ...(tag ? { lang: tag } : {}), serif: family('serif'), sans: family('sans-serif'), theme: family(themeFamily) };
}

/** How the texts of a language are drawn. */
export interface DrawnWriting {
  /** Another value means that the same text was drawn again, in other letters. */
  readonly look: string | null;
  /** The writing a question or a meeting may say it was shown in: only one that this device can draw. */
  readonly writing: string | null;
}
/** A system can answer after the text is there, and then the screen hears of it. The text only changes with the answer if
 * the answer names a font. */
export function useDrawnWriting(tag: string | null | undefined): DrawnWriting {
  const font = useWritingFont(tag || null);
  return useMemo(() => ({ look: tag ? font.state === 'drawn' && font.family ? `${tag}+font` : tag : null,
    writing: tag && font.state === 'drawn' ? tag : null }), [tag, font]);
}
