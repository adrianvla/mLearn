import { createContext, useContext, useMemo } from 'react';
import { worded, type Language, type Said, type Worded } from './texts';

/** The language of the interface. It is set once at the root, and again at the root of a web view, which has a tree of its own. */
const InterfaceLanguage = createContext<Language>('en');
export const TextsProvider = InterfaceLanguage.Provider;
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
