import type { PluginSummary } from '@mlearn/contracts';
import { languageOption, type LanguageOption } from '../linguistic';

export function packageOptions(plugins: readonly PluginSummary[]): LanguageOption[] {
  return plugins.filter(plugin => plugin.capabilities.includes('read')).map(plugin => languageOption(plugin, 'Language package'));
}
