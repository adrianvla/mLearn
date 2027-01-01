import type { PluginSummary } from '@mlearn/contracts';
import { text, type Said } from '@mlearn/texts';
import { languageOption, type LanguageOption } from '../linguistic';

/** A package that does not say what its language is called. */
export const unnamedLanguage = text('language.unnamed');

export function packageOptions(plugins: readonly PluginSummary[]): LanguageOption<Said>[] {
  return plugins.filter(plugin => plugin.capabilities.includes('read')).map(plugin => languageOption(plugin, unnamedLanguage));
}
