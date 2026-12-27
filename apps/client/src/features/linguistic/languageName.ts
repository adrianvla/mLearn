import type { PluginSummary } from '@mlearn/contracts';

/** The name of a language, with the writing it quotes. A name can stand on the screen of another language, so it always
 * says which writing it has: `null` claims nothing, where a missing value would mean the language of the screen. */
export interface LanguageName { readonly label: string; readonly quotes: string | null }
export interface LanguageOption extends LanguageName { readonly value: string }

export function languageName(plugin: PluginSummary | undefined, unnamed: string): LanguageName {
  return { label: plugin?.displayName ?? unnamed, quotes: plugin?.writing ?? null };
}
/** One language in a list of them. */
export function languageOption(plugin: PluginSummary, unnamed = plugin.id): LanguageOption {
  return { value: plugin.id, ...languageName(plugin, unnamed) };
}
