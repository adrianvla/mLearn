import type { LearningLine, LearningReport } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';

const DAY = 86_400_000;
const YEAR = 365 * DAY;
const chance = (value: number) => 1 / (1 + Math.exp(-value));

export interface LearningChange {
  /** Shares from 0 to 1, oldest first, each with where it lies two times out of three. */
  readonly points: readonly { readonly at: number; readonly value: number; readonly low: number; readonly high: number }[];
  readonly line: Phrase;
}

/** The kinds of question whose answers say enough about how words stay, the surest first. Before them stands the average
 * of all kinds, which says something only once every kind was asked. */
export function learningLines(report: LearningReport, packageId: string | null): LearningLine[] {
  const known = report.lines.filter(line => line.about === 'holds' && !line.tooLittle
    && (line.label === null || packageId === null || line.packageId === packageId));
  return known.sort((a, b) => Number(a.label !== null) - Number(b.label !== null) || a.now.error - b.now.error);
}

/** How well words stay a week after a right answer, over the last year. */
export function learningChange(line: LearningLine, now: number): LearningChange {
  const rows = [...line.before.filter(point => now - point.at >= DAY && now - point.at <= YEAR), { ...line.now, at: now }];
  const points = rows.map(({ at, value, error }) => ({ at, value: chance(value), low: chance(value - error), high: chance(value + error) }));
  const first = rows[0];
  const difference = line.now.value - first.value;
  // Less than twice the doubt of both ends can be chance.
  const isSure = Math.abs(difference) > 2 * Math.hypot(line.now.error, first.error);
  const often = Math.round(chance(line.now.value) * 10);
  const stays = often >= 10 ? text('learning.nearlyAll') : often <= 0 ? text('learning.hardlyAny') : text('learning.about', { times: often });
  const since = first.at;
  const said = rows.length < 2 ? stays : text(!isSure ? 'learning.same' : difference > 0 ? 'learning.more' : 'learning.less', { stays, since });
  return { points, line: said };
}
