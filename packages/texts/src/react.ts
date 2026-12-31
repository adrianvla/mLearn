import { createContext, useContext, useMemo } from 'react';
import { worded, type Language, type Phrase, type Worded } from './texts';

/** The language of the interface. It is set once at the root, and again at the root of a web view, which has a tree of its own. */
const InterfaceLanguage = createContext<Language>('en');
export const TextsProvider = InterfaceLanguage.Provider;

export interface Reader {
  /** For a property that takes a string: a label, a hint, a placeholder. */
  (given: Phrase | string): string;
  (given: Phrase | string | undefined): string | undefined;
  /** For a text that is drawn, with the places where it quotes. */
  readonly drawn: (given: Phrase | string) => Worded;
}
/** Words a phrase where it is drawn, so that another language redraws it. */
export function useTexts(): Reader {
  const language = useContext(InterfaceLanguage);
  return useMemo(() => {
    const drawn = (given: Phrase | string) => worded(language, given);
    const read = (given: Phrase | string | undefined) => given === undefined ? undefined : drawn(given).text;
    return Object.assign(read, { drawn }) as Reader;
  }, [language]);
}
