import type { KnowledgeProjection } from '@mlearn/contracts';

export type KnowledgeState = { readonly label: 'Known' | 'Unknown' | 'Known?' | 'Unknown?'; readonly tone: 'positive' | 'negative' };

/** The state label for a projection, on every surface that shows a word's state. The learner's claim or Review
 * evidence is stated plainly, the learner model's inference carries "?", and a projection with none of them has
 * no state to show. */
export function knowledgeState(projection: KnowledgeProjection | undefined): KnowledgeState | null {
    const asserted = projection?.claim ?? projection?.assessed ?? null;
    if (asserted !== null) return asserted ? { label: 'Known', tone: 'positive' } : { label: 'Unknown', tone: 'negative' };
    if (projection?.prediction == null) return null;
    return projection.prediction >= 0.5 ? { label: 'Known?', tone: 'positive' } : { label: 'Unknown?', tone: 'negative' };
}
