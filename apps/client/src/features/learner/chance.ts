import type { ChanceBasis, LinkChance } from '@mlearn/contracts';

const DAY = 86_400_000;
/** Half of the scale: a chance that can lie anywhere says nothing. */
const UNSURE = 0.5;
/** After this many days it is the time that explains a low chance. */
const LONG_AGO = 30;
/** Why nothing the learner did counts for the chance. */
const UNPROVEN: Record<Exclude<ChanceBasis, 'answers'>, string> = {
  usual: 'not asked yet',
  worked_out: 'asked, but worked out each time',
  unproven: 'asked, but not yet recalled without help',
};

function share(manages: number): string {
  const often = Math.round(manages * 10);
  return often >= 10 ? 'nearly always' : often <= 0 ? 'hardly ever' : `about ${often} in 10 times`;
}

function daysSince(at: number, now: number): number {
  return Math.max(0, Math.floor((now - at) / DAY));
}

function ago(days: number): string {
  if (days < 1) return 'today';
  if (days < 2) return 'yesterday';
  if (days < 14) return `${days} days ago`;
  return days < 60 ? `${Math.floor(days / 7)} weeks ago` : `${Math.floor(days / 30)} months ago`;
}

/** Asked where the last answer was a miss. The chance leaves a miss out if its answer had just been shown. */
function isMostlyRight({ answers, misses }: LinkChance): boolean {
  const leftOut = Math.round(misses) < 1 ? 1 : 0;
  const whole = Math.max(1, Math.round(answers) + leftOut);
  return Math.min(whole, Math.round(misses) + leftOut) * 2 < whole;
}

/** Mostly missed, today or yesterday, and still likely: then it is the answer shown after the miss that is remembered. */
function freshMiss(chance: LinkChance, now: number): LinkChance['last'] {
  const { manages, last } = chance;
  if (!last || last.said || last.got !== 'wrong' || daysSince(last.at, now) >= 2) return undefined;
  return manages >= 0.5 && !isMostlyRight(chance) ? last : undefined;
}

/** What carries the chance: the last answer and how long ago it was. The misses only where they explain a low chance. */
function reason(chance: LinkChance, now: number): string {
  const { manages, basis, answers, misses, last } = chance;
  if (basis !== 'answers') return `${UNPROVEN[basis]}, so what is usual for you`;
  const whole = Math.max(1, Math.round(answers));
  const missed = Math.min(whole, Math.round(misses));
  const isLow = manages < 0.5;
  const often = `${missed} of ${whole} missed`;
  if (!last) return isLow && missed ? often : `${whole} ${whole === 1 ? 'answer' : 'answers'}`;
  const days = daysSince(last.at, now);
  if (last.said) return `${last.got === 'right' ? 'you said so' : 'you said you don’t know it'} ${ago(days)}`;
  if (last.got === 'wrong') return isMostlyRight(chance) && !isLow ? `mostly right, but missed ${ago(days)}` : `you missed it ${ago(days)}`;
  return isLow && days < LONG_AGO && missed ? often : `${last.got === 'right' ? 'you had it right' : last.got === 'shaky' ? 'you only just had it right' : 'you had part of it right'} ${ago(days)}`;
}

/** Why mLearn believes what it does about one link. The words it could be worked out from only explain; they are no part
 * of the chance. */
export function chanceLine(chance: LinkChance, now: number, through: readonly string[] = []): string {
  const { manages, between } = chance;
  const unsure = between[1] - between[0] > UNSURE;
  const expected = unsure ? 'Hard to say whether you’d know it' : `You’d know it ${share(manages)}`;
  const help = through.length ? ` · could be worked out from ${through.join(', ')}` : '';
  const fresh = freshMiss(chance, now);
  if (fresh) return `You missed it ${ago(daysSince(fresh.at, now))}, and the answer is still fresh${help}`;
  return `${expected}: ${reason(chance, now)}${help}`;
}
