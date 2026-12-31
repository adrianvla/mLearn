import type { Got } from '@mlearn/contracts';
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

const places: Record<string, string> = {
  review: 'Review', practice: 'Practice', calibration: 'Word Sync', assessment: 'Assessment', inspector: 'Inspector',
  reader: 'Reader', watch: 'Watch', messenger: 'Messenger', knowledge: 'Knowledge',
  anki: 'Anki',
};

/** Where in the app something happened. */
export const placeLabel = (place: string) => places[place] ?? place;
