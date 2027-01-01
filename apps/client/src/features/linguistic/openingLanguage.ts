import type { PackageSummary, Snapshot } from '@mlearn/contracts';

/** The language a screen opens with, of those it can show: the one being learned, or the first. */
export function openingLanguage(snapshot: Pick<Snapshot, 'viewPreferences'>, languages: readonly PackageSummary[]): string {
  const learning = snapshot.viewPreferences?.learningLanguage;
  return (languages.find(language => language.id === learning) ?? languages[0])?.id ?? '';
}
