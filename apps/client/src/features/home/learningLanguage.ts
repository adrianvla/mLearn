import { useSyncExternalStore } from 'react';
import type { PluginSummary } from '@mlearn/contracts';

// What the learner is working with now, as the picker on Home always was: it is not learner state and is not saved.
let chosen = '';
const listeners = new Set<() => void>();
function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => { listeners.delete(listener); };
}
function choose(id: string) {
  chosen = id;
  listeners.forEach(listener => listener());
}

/** The installed languages and the one being learned: the learner's choice while it is installed, else the first. */
export function useLearningLanguage(installed: readonly PluginSummary[] | undefined) {
  const wanted = useSyncExternalStore(subscribe, () => chosen, () => '');
  const languages = installed?.filter(plugin => plugin.capabilities.includes('read')) ?? [];
  const learning = languages.find(plugin => plugin.id === wanted) ?? languages[0];
  return { languages, learning, choose };
}
