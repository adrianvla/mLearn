import type { PackageSummary } from '@mlearn/contracts';
import { text, type Said } from '@mlearn/texts';
import { languageOption, type LanguageOption } from '../linguistic';

/** A package that does not say what its language is called. */
export const unnamedLanguage = text('language.unnamed');

export function packageOptions(packages: readonly PackageSummary[]): LanguageOption<Said>[] {
  return packages.filter(item => item.capabilities.includes('read')).map(item => languageOption(item, unnamedLanguage));
}
