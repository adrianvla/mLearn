import type { EvidenceLimit, OutcomeProvenance } from '@mlearn/contracts';

const source: Record<OutcomeProvenance, string> = {
  community_list: 'This list comes from a community source, not an official syllabus',
  authored_curriculum: 'This curriculum was written for the language package, not an official syllabus',
  assessment_mapping: 'This maps to an external assessment',
};

const plural = (count: number, one: string, many: string) => `${count.toLocaleString()} ${count === 1 ? one : many}`;

export function limitText(limit: EvidenceLimit): string {
  switch (limit.kind) {
    case 'not_official': return `${source[limit.provenance]}. Nothing here is an official score.`;
    case 'no_success_condition': return 'No pass mark is defined, so readiness can’t be concluded.';
    case 'unavailable_group': return `Nothing can be concluded about ${limit.label}: it isn’t available in this language package.`;
    case 'claims_are_not_measurements':
      return `${plural(limit.count, 'item is', 'items are')} only marked by you; a mark isn’t a measurement.`;
    case 'unmeasured': return `${plural(limit.count, 'item has', 'items have')} no measurement yet, so their state is open.`;
    case 'self_graded': return 'You graded each answer after seeing it; answers weren’t checked independently.';
    case 'sample': return `${limit.section}: ${plural(limit.drawn, 'item', 'items')} of ${limit.pool.toLocaleString()} were asked; the other ${(limit.pool - limit.drawn).toLocaleString()} weren’t tested.`;
    case 'no_pass_mark': return `${limit.section} has no pass mark, so its count isn’t a pass or a fail.`;
    case 'late_not_scored': return `${plural(limit.count, 'answer', 'answers')} came after the time limit and ${limit.count === 1 ? 'isn’t' : 'aren’t'} scored.`;
    case 'unanswered': return `${plural(limit.count, 'item was', 'items were')} left unanswered and ${limit.count === 1 ? 'isn’t' : 'aren’t'} scored.`;
    case 'package': return limit.text;
  }
}

export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, '0')}`;
}
