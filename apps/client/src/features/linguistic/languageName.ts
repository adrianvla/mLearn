import type { PluginSummary } from '@mlearn/contracts';
import type { Said } from '@mlearn/texts';

/** The name of a language, with the writing it quotes. A name can stand on the screen of another language, so it always
 * says which writing it has: `null` claims nothing, where a missing value would mean the language of the screen. */
export interface LanguageName<Label extends Said = string> { readonly label: Label; readonly quotes: string | null }
export interface LanguageOption<Label extends Said = string> extends LanguageName<Label> { readonly value: string }

export function languageName<Unnamed extends Said>(plugin: PluginSummary | undefined, unnamed: Unnamed): LanguageName<string | Unnamed> {
  return { label: plugin?.displayName ?? unnamed, quotes: plugin?.writing ?? null };
}
/** One language in a list of them. */
export function languageOption(plugin: PluginSummary): LanguageOption<string>;
export function languageOption<Unnamed extends Said>(plugin: PluginSummary, unnamed: Unnamed): LanguageOption<string | Unnamed>;
export function languageOption(plugin: PluginSummary, unnamed: Said = plugin.id): LanguageOption<Said> {
  return { value: plugin.id, ...languageName(plugin, unnamed) };
}
