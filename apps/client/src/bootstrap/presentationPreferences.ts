import { useSyncExternalStore } from 'react';

// Presentation preferences, not learner state: how this window shows a surface.
// Web persists them in localStorage; other hosts keep them for the running session.
const storage = typeof localStorage === 'undefined' ? null : localStorage;

function preference(key: string, fallback: boolean) {
  const listeners = new Set<() => void>();
  const stored = storage?.getItem(key);
  let enabled = stored ? stored === 'true' : fallback;
  const subscribe = (listener: () => void) => {
    listeners.add(listener);
    return () => { listeners.delete(listener); };
  };
  const save = (next: boolean) => {
    enabled = next;
    if (next === fallback) storage?.removeItem(key); else storage?.setItem(key, String(next));
    listeners.forEach(listener => listener());
  };
  return (): readonly [boolean, (value: boolean) => void] =>
    [useSyncExternalStore(subscribe, () => enabled, () => fallback), save];
}

/** Reveals diagnostic surfaces. */
export const useDeveloperMode = preference('mlearn.developerMode', false);
/** Whether a wide Reader shows its pages beside the source; open until the learner closes it. */
export const usePageRail = preference('mlearn.reader.pages', true);
