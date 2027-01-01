import type { Environment, Got } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';
import type { BadgeState } from '@mlearn/ui/badge';

/** Worded as Review words it when an answer is checked. */
export const verdict: Record<Got, { readonly label: Phrase; readonly state: BadgeState }> = {
  right: { label: text('verdict.right'), state: 'positive' },
  shaky: { label: text('verdict.shaky'), state: 'warning' },
  part: { label: text('verdict.part'), state: 'warning' },
  wrong: { label: text('verdict.wrong'), state: 'negative' },
  skip: { label: text('verdict.notChecked'), state: 'neutral' },
  unjudged: { label: text('verdict.notChecked'), state: 'neutral' },
};

const environments: Record<Environment, Phrase> = {
  review: text('place.review'), practice: text('practice.title'), assessment: text('assessment.one'), word_sync: text('activity.wordSync'),
  reader: text('place.reader'), watch: text('activity.watch'), messenger: text('activity.messenger'), knowledge: text('place.knowledge'), outside: text('place.otherApp'),
};

/** Where something happened. */
export const environmentLabel = (environment: Environment | null) =>
  environment ? environments[environment] : text('place.otherVersion');
