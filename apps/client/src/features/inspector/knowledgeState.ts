import type { KnowledgeState } from '@mlearn/contracts';

export type KnowledgeLabel = { readonly label: 'Known' | 'Unknown' | 'Known?' | 'Unknown?'; readonly tone: 'positive' | 'negative' };

const labels = {
    known: { label: 'Known', tone: 'positive' },
    unknown: { label: 'Unknown', tone: 'negative' },
    inferred_known: { label: 'Known?', tone: 'positive' },
    inferred_unknown: { label: 'Unknown?', tone: 'negative' },
} as const satisfies Record<Exclude<KnowledgeState, 'untracked'>, KnowledgeLabel>;

/** The label of a state, on every surface that shows one. The "?" says the state comes from mLearn and not from the
 * learner; it never says how sure mLearn is. An untracked word has nothing to show. */
export const knowledgeState = (state: KnowledgeState | undefined): KnowledgeLabel | null =>
    state && state !== 'untracked' ? labels[state] : null;
