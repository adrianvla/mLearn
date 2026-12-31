import type { PluginSummary } from '@mlearn/contracts';
import { languageOption, type LanguageOption } from '../linguistic';

/** A package that does not say what its language is called. */
export const unnamedLanguage = 'Unnamed language';

export function packageOptions(plugins: readonly PluginSummary[]): LanguageOption[] {
  return plugins.filter(plugin => plugin.capabilities.includes('read')).map(plugin => languageOption(plugin, unnamedLanguage));
}
