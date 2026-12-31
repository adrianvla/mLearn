import type { Environment, Got } from '@mlearn/contracts';
import type { BadgeState } from '@mlearn/ui/badge';

/** Worded as Review words it when an answer is checked. */
export const verdict: Record<Got, { readonly label: string; readonly state: BadgeState }> = {
  right: { label: 'Correct', state: 'positive' },
  shaky: { label: 'Almost', state: 'warning' },
  part: { label: 'Partly correct', state: 'warning' },
  wrong: { label: 'Incorrect', state: 'negative' },
  skip: { label: 'Not checked', state: 'neutral' },
  unjudged: { label: 'Not checked', state: 'neutral' },
};

const environments: Record<Environment, string> = {
  review: 'Review', practice: 'Practice', assessment: 'Assessment', word_sync: 'Word Sync',
  reader: 'Reader', watch: 'Watch', messenger: 'Messenger', knowledge: 'Knowledge', outside: 'Another app',
};

/** Where something happened. */
export const environmentLabel = (environment: Environment | null) =>
  environment ? environments[environment] : 'Another version of mLearn';
