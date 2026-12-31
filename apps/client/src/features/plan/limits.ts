import type { EvidenceLimit, OutcomeProvenance } from '@mlearn/contracts';

const source: Record<OutcomeProvenance, string> = {
  community_list: 'Community list, not an official syllabus or score',
  authored_curriculum: 'Written for this package, not an official syllabus or score',
  assessment_mapping: 'Mapped to an external assessment, not an official score',
};

const plural = (count: number, one: string, many: string) => `${count.toLocaleString()} ${count === 1 ? one : many}`;

/** One row of a limits table: what the limit is about, and what can't be concluded from it. */
export function limitRow(limit: EvidenceLimit): { readonly label: string; readonly value: string } {
  switch (limit.kind) {
    case 'not_official': return { label: 'Source', value: source[limit.provenance] };
    case 'no_success_condition': return { label: 'Readiness', value: 'No pass mark defined' };
    case 'unavailable_group': return { label: limit.label, value: 'Not in this package, nothing concluded' };
    case 'claims_are_not_measurements':
      return { label: 'Marked by you', value: `${plural(limit.count, 'item', 'items')}, not measured` };
    case 'unmeasured': return { label: 'Without data', value: `${plural(limit.count, 'item', 'items')}, state open` };
    case 'self_graded': return { label: 'Grading', value: 'Self-graded after seeing the answer' };
    case 'sample': return { label: limit.section,
      value: `${limit.drawn.toLocaleString()} of ${limit.pool.toLocaleString()} asked, ${(limit.pool - limit.drawn).toLocaleString()} untested` };
    case 'no_pass_mark': return { label: limit.section, value: 'No pass mark, not a pass or a fail' };
    case 'late_not_scored': return { label: 'After time', value: `${plural(limit.count, 'answer', 'answers')}, not scored` };
    case 'unanswered': return { label: 'Unanswered', value: `${plural(limit.count, 'item', 'items')}, not scored` };
    case 'package': return { label: 'Package note', value: limit.text };
  }
}

export function duration(seconds: number): string {
  const minutes = Math.floor(seconds / 60);
  return `${minutes}:${String(seconds % 60).padStart(2, '0')}`;
}
