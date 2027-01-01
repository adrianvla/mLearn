import { createContext, createElement, useContext, useLayoutEffect, useMemo, type PropsWithChildren } from 'react';
import { worded, type Language, type Said, type Worded } from './texts';

const InterfaceLanguage = createContext<Language>('en');
/** The language of the interface. It is set once at the root, and again at the root of a web view, which is a page of its own.
 * The page says it too, for screen readers and for the rules of hyphenation. */
export function TextsProvider({ value, children }: PropsWithChildren<{ readonly value: Language }>) {
  useLayoutEffect(() => {
    if (typeof document !== 'undefined') document.documentElement.lang = value === 'xx-long' ? 'en' : value;
  }, [value]);
  return createElement(InterfaceLanguage.Provider, { value }, children);
}
/** For the root of a web view, which has to be told. */
export const useInterfaceLanguage = () => useContext(InterfaceLanguage);

export interface Reader {
  /** For a property that takes a string: a label, a hint, a placeholder. */
  (given: Said): string;
  (given: Said | undefined): string | undefined;
  /** For a text that is drawn, with the places where it quotes. */
  readonly drawn: (given: Said) => Worded;
}
/** Words a phrase where it is drawn, so that another language redraws it. */
export function useTexts(): Reader {
  const language = useContext(InterfaceLanguage);
  return useMemo(() => {
    const drawn = (given: Said) => worded(language, given);
    const read = (given: Said | undefined) => given === undefined ? undefined : drawn(given).text;
    return Object.assign(read, { drawn }) as Reader;
  }, [language]);
}
