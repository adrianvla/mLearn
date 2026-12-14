import { createContext, useContext } from 'react';
import type { ViewPreferences } from '@mlearn/contracts';
import type { LevelScaleChoice } from '@mlearn/ui/inline-word';

/** Only an acknowledged native value is published; this context owns no persistence. */
export const ViewPreferencesContext = createContext<{
  value: ViewPreferences | null;
  publish: (value: ViewPreferences | null) => void;
} | null>(null);

/** Until the learner chooses, the active language's own scale marks words. */
export function useInlineLevelScale(): LevelScaleChoice {
  const value = useContext(ViewPreferencesContext)?.value;
  return value?.inlineLevelScaleChosen ? value.inlineLevelScale : undefined;
}
export function useStarCollapse() {
  return useContext(ViewPreferencesContext)?.value?.starCollapse ?? 'auto';
}
export function useViewPreferences() {
  const context = useContext(ViewPreferencesContext);
  if (!context) throw new Error('RuntimeProvider is missing');
  return context;
}
