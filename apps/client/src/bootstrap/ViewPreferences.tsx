import { createContext, useContext, useRef, type ComponentType } from 'react';
import type { Environment, ViewPreferences, WordMark } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import type { LevelScaleChoice } from '@mlearn/ui/inline-word';
import { createPageContext } from '@mlearn/ui/page-context';

/** What Rust keeps about how things are shown; this context owns no persistence. */
export const ViewPreferencesContext = createContext<{
  value: ViewPreferences | null;
  publish: (value: ViewPreferences | null) => void;
} | null>(null);

/** Where the text of this page stands. */
export const TextEnvironment = createPageContext<Environment | null>(null);

/** A page that draws words. Everything on it takes what is drawn around them from its environment. */
export function standsIn(environment: Environment, Screen: ComponentType) {
  return function Page() {
    return <TextEnvironment.Provider value={environment}><Screen /></TextEnvironment.Provider>;
  };
}

/** What is drawn around words here: what the learner chose, else what Rust says of this environment.
 * Nothing until Rust has answered. */
export function useWordMarks(): Record<WordMark, boolean> {
  const environment = useContext(TextEnvironment);
  if (!environment) throw new Error('This page does not say where its text stands');
  const value = useContext(ViewPreferencesContext)?.value;
  const marks = value?.marks.find(marks => marks.environment === environment);
  return { level: marks?.level ?? false, reading: marks?.reading ?? false };
}

/** Until the learner chooses, the active language's own scale marks words. */
export function useInlineLevelScale(): LevelScaleChoice {
  const { level } = useWordMarks();
  const value = useContext(ViewPreferencesContext)?.value;
  if (!level) return null;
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

/** A choice shows at once. One that could not be saved is taken back, and the caller says so. */
export function useViewChoice() {
  const { value, publish } = useViewPreferences();
  const latest = useRef(0);
  return async (change: Partial<ViewPreferences>, save: () => Promise<ViewPreferences>) => {
    const choice = ++latest.current;
    if (value) publish({ ...value, ...change });
    try {
      const accepted = await save();
      if (choice === latest.current) publish(accepted);
    } catch (cause) {
      if (choice === latest.current) publish(value);
      throw cause;
    }
  };
}

export function useWordMarkChoice(client: RuntimeClient) {
  const { value } = useViewPreferences();
  const choose = useViewChoice();
  return (environment: Environment, mark: WordMark, shown: boolean) => choose({
    marks: value?.marks.map(marks => marks.environment === environment ? { ...marks, [mark]: shown } : marks) ?? [],
  }, () => client.showWordMark(environment, mark, shown));
}

/** Whether a wide Reader shows its pages beside the source; open until the learner closes it. */
export function usePageRail(client: RuntimeClient) {
  const { value } = useViewPreferences();
  const choose = useViewChoice();
  return [value?.pageRail ?? true, (pageRail: boolean) => choose({ pageRail }, () => client.showPageRail(pageRail))] as const;
}
