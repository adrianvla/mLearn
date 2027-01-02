import type { ReviewGrade, AskedPart, Way } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';

/** Width from which the panel and its controls scale up. */
export const tabletWidth = 768;
/** Below this window width controls drop their key caps, so that they stay on one row. */
export const keyCapWidth = 500;
/** Largest share of the window height the question panel may claim as its minimum. */
export const cardHeightShare = 0.4;

/** Grades share one tonal family from the theme's pill tones; Easy is the info tone, never an inverted block. */
export const ratingActions = [
  { key: '1', label: text('review.grade.missed'), quality: 'missed', easy: false, tone: 'negative' },
  { key: '2', label: text('review.grade.struggled'), quality: 'struggled', easy: false, tone: 'warning' },
  { key: '3', label: text('review.grade.fluent'), quality: 'fluent', easy: false, tone: 'positive' },
  { key: '4', label: text('review.grade.easy'), quality: 'fluent', easy: true, tone: 'info' },
] as const;
export type RatingAction = typeof ratingActions[number];
export type RatingState = {
  readonly expanded: boolean;
  readonly pending: { readonly key: string; readonly at: number } | null;
  readonly drafts: Readonly<Record<string, ReviewGrade>>;
  /** While an answer is corrected: what it counts as until then. */
  readonly kept: Readonly<Record<string, ReviewGrade>>;
};
export type RatingResult = {
  readonly state: RatingState;
  readonly grades: ReviewGrade[] | null;
  readonly handled: boolean;
};
const isGrade = (grade: ReviewGrade | undefined, action: RatingAction) => grade?.quality === action.quality && grade.easy === action.easy;
/** What an answer counts as, in the words of the buttons that give it and in the order of its parts. One word if it is the
 * same for all of them, nothing if none was rated. */
export function keptLabels(parts: readonly AskedPart[], kept: readonly ReviewGrade[]): readonly Phrase[] {
  const actions = parts.map(part => ratingActions.find(action => isGrade(kept.find(grade => grade.partId === part.id), action)));
  if (!actions.some(Boolean)) return [];
  return (new Set(actions).size === 1 ? actions.slice(0, 1) : actions).map(action => action?.label ?? text('review.skipPart'));
}
export function initialRating(expanded = false, kept: readonly ReviewGrade[] = []): RatingState {
  return { expanded, pending: null, drafts: {}, kept: Object.fromEntries(kept.map(grade => [grade.partId, grade])) };
}
/** Opens or closes the single parts. What was chosen there goes with them: a grade that nobody sees never counts. */
export const toggled = (state: RatingState): RatingState => ({ ...state, expanded: !state.expanded, pending: null, drafts: {} });
/** The grade that stands chosen for a part: what was just picked, or what the answer counts as until now. */
export const chosen = (state: RatingState, partId: string): ReviewGrade | undefined => state.drafts[partId] ?? state.kept[partId];
export const isChosen = (state: RatingState, partId: string, action: RatingAction): boolean => isGrade(chosen(state, partId), action);
export function ratingGrade(partId: string, action: RatingAction, way: Way): ReviewGrade {
  return { partId, quality: action.quality, easy: action.easy, way };
}
export function rateAll(parts: readonly AskedPart[], state: RatingState, action: RatingAction, way: Way): ReviewGrade[] {
  return parts.map(part => state.drafts[part.id]
    ? state.drafts[part.id] : ratingGrade(part.id, action, way));
}
export function ratePart(parts: readonly AskedPart[], state: RatingState, grade: ReviewGrade): RatingResult {
  const drafts = { ...state.drafts, [grade.partId]: grade };
  const next = { ...state, pending: null, drafts };
  return {
    state: next, handled: true,
    grades: parts.every(part => chosen(next, part.id)) ? parts.flatMap(part => chosen(next, part.id) ?? []) : null,
  };
}
/** Chords expire by event timestamp, not a timer that can submit while focus changes. */
export function ratingKey(parts: readonly AskedPart[], state: RatingState, key: string, at: number, workedOut: boolean): RatingResult {
  const way = workedOut ? 'worked_out' : 'remembered';
  const pending = state.pending && at - state.pending.at <= 1500 ? state.pending : null;
  const action = ratingActions.find(item => item.key === key);
  if (key === 'Escape') return {
    state: pending || !state.expanded ? { ...state, pending: null } : toggled(state), grades: null,
    handled: !!pending || state.expanded,
  };
  if (action) {
    if (!state.expanded || pending?.key === key)
      return { state: { ...state, pending: null }, grades: rateAll(parts, state, action, way), handled: true };
    return { state: { ...state, pending: { key, at } }, grades: null, handled: true };
  }
  if (state.expanded && pending) {
    const matching = parts.filter(part => part.mnemonic?.toLowerCase() === key.toLowerCase());
    const pendingAction = ratingActions.find(item => item.key === pending.key);
    // Ambiguous package mnemonics remain touch/click accessible; never guess.
    if (matching.length === 1 && pendingAction)
      return ratePart(parts, state, ratingGrade(matching[0].id, pendingAction, way));
  }
  return { state: { ...state, pending }, grades: null, handled: false };
}

export type LearningKeyContext = {
  readonly repeat: boolean;
  readonly composing: boolean;
  readonly prevented: boolean;
  readonly editable: boolean;
  readonly selected: boolean;
  readonly modal: boolean;
  readonly modified: boolean;
};
export function learningKeyAllowed(context: LearningKeyContext): boolean {
  return !Object.values(context).some(Boolean);
}
