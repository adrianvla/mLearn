import type { PackageSummary } from '@mlearn/contracts';
import type { Said } from '@mlearn/texts';

/** The name of a language, with the writing it quotes. A name can stand on the screen of another language, so it always
 * says which writing it has: `null` claims nothing, where a missing value would mean the language of the screen. */
export interface LanguageName<Label extends Said = string> { readonly label: Label; readonly quotes: string | null }
export interface LanguageOption<Label extends Said = string> extends LanguageName<Label> { readonly value: string }

export function languageName<Unnamed extends Said>(item: PackageSummary | undefined, unnamed: Unnamed): LanguageName<string | Unnamed> {
  return { label: item?.displayName ?? unnamed, quotes: item?.writing ?? null };
}
/** One language in a list of them. */
export function languageOption(item: PackageSummary): LanguageOption<string>;
export function languageOption<Unnamed extends Said>(item: PackageSummary, unnamed: Unnamed): LanguageOption<string | Unnamed>;
export function languageOption(item: PackageSummary, unnamed: Said = item.id): LanguageOption<Said> {
  return { value: item.id, ...languageName(item, unnamed) };
}
