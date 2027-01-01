import type { EvidenceLimit, OutcomeProvenance } from '@mlearn/contracts';
import { text, type Phrase, type Said } from '@mlearn/texts';

const source: Record<OutcomeProvenance, Phrase> = {
  community_list: text('plan.fromCommunity'),
  authored_curriculum: text('plan.fromPackage'),
  assessment_mapping: text('plan.fromAssessment'),
};

/** One row of a limits table: what the limit is about, and what can't be concluded from it. */
export function limitRow(limit: EvidenceLimit): { readonly label: Said; readonly value: Said } {
  switch (limit.kind) {
    case 'not_official': return { label: text('plan.source'), value: source[limit.provenance] };
    case 'no_success_condition': return { label: text('plan.readiness'), value: text('plan.noPassMarkDefined') };
    case 'unavailable_group': return { label: limit.label, value: text('plan.notInPackage') };
    case 'claims_are_not_measurements':
      return { label: text('plan.markedByYou'), value: text('plan.notMeasured', { count: limit.count }) };
    case 'unmeasured': return { label: text('plan.withoutData'), value: text('plan.stateOpen', { count: limit.count }) };
    case 'self_graded': return { label: text('assessment.grading'), value: text('assessment.selfGradedAfter') };
    case 'sample': return { label: limit.section,
      value: text('plan.sample', { drawn: limit.drawn, pool: limit.pool, untested: limit.pool - limit.drawn }) };
    case 'no_pass_mark': return { label: limit.section, value: text('assessment.noPassMark') };
    case 'late_not_scored': return { label: text('assessment.late'), value: text('plan.answersNotScored', { count: limit.count }) };
    case 'unanswered': return { label: text('assessment.unanswered'), value: text('plan.itemsNotScored', { count: limit.count }) };
    case 'practice_only': return { label: text('plan.practice'), value: text('plan.practiceOnly') };
  }
}

export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, '0')}`;
}
