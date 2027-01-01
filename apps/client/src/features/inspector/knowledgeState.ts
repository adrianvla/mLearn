import type { KnowledgeState } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';

export type KnowledgeLabel = { readonly label: Phrase; readonly tone: 'positive' | 'negative' };

const labels = {
    known: { label: text('state.known'), tone: 'positive' },
    unknown: { label: text('state.unknown'), tone: 'negative' },
    inferred_known: { label: text('state.knownGuess'), tone: 'positive' },
    inferred_unknown: { label: text('state.unknownGuess'), tone: 'negative' },
} as const satisfies Record<Exclude<KnowledgeState, 'untracked'>, KnowledgeLabel>;

/** The label of a state, on every surface that shows one. The "?" says the state comes from mLearn and not from the
 * learner; it never says how sure mLearn is. An untracked word has nothing to show. */
export const knowledgeState = (state: KnowledgeState | undefined): KnowledgeLabel | null =>
    state && state !== 'untracked' ? labels[state] : null;
