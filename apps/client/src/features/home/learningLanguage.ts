import { useState } from 'react';
import type { PluginSummary } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { useViewChoice, useViewPreferences } from '../../bootstrap/ViewPreferences';
import { failure, type Failure } from '../failure';

/** The installed languages and the one being learned. A chosen language that is gone is `missing`: nothing takes its place
 * until the learner chooses again. */
export function useLearningLanguage(client: RuntimeClient | null, installed: readonly PluginSummary[] | undefined) {
  const chosen = useViewPreferences().value?.learningLanguage ?? null;
  const save = useViewChoice();
  const [unsaved, setUnsaved] = useState<Failure | null>(null);
  const languages = installed?.filter(plugin => plugin.capabilities.includes('read')) ?? [];
  const learning = chosen === null ? languages[0] : languages.find(plugin => plugin.id === chosen);
  async function choose(id: string) {
    if (!client) return;
    setUnsaved(null);
    try { await save({ learningLanguage: id }, () => client.chooseLearningLanguage(id)); }
    catch (cause) { setUnsaved(failure(cause, text('language.learnedNotChanged'))); }
  }
  return { languages, learning, missing: installed !== undefined && chosen !== null && !learning, unsaved,
    choose: (id: string) => { void choose(id); } };
}
