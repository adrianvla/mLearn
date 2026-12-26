import type { LinkChance } from '@mlearn/contracts';

const DAY = 86_400_000;
/** Half of the scale: a chance that can lie anywhere says nothing. */
const UNSURE = 0.5;
/** After this many days it is the time that explains a low chance. */
const LONG_AGO = 30;

function share(manages: number): string {
  const often = Math.round(manages * 10);
  return often >= 10 ? 'nearly always' : often <= 0 ? 'hardly ever' : `about ${often} in 10 times`;
}

function ago(days: number): string {
  if (days < 1) return 'today';
  if (days < 2) return 'yesterday';
  if (days < 14) return `${days} days ago`;
  return days < 60 ? `${Math.floor(days / 7)} weeks ago` : `${Math.floor(days / 30)} months ago`;
}

/** What carries the chance: the last answer and how long ago it was. The misses only where they explain a low chance. */
function reason({ manages, basis, answers, misses, last }: LinkChance, now: number): string {
  if (basis === 'usual') return 'not asked yet, so what is usual for you';
  const whole = Math.max(1, Math.round(answers));
  const missed = Math.min(whole, Math.round(misses));
  const isLow = manages < 0.5;
  const often = `${missed} of ${whole} missed`;
  if (!last) return isLow && missed ? often : `${whole} ${whole === 1 ? 'answer' : 'answers'}`;
  const days = Math.max(0, Math.floor((now - last.at) / DAY));
  if (last.said) return `${last.right ? 'you said so' : 'you said you don’t know it'} ${ago(days)}`;
  if (!last.right) return missed * 2 < whole && !isLow ? `mostly right, but missed ${ago(days)}` : `you missed it ${ago(days)}`;
  return isLow && days < LONG_AGO && missed ? often : `you had it right ${ago(days)}`;
}

/** Why mLearn believes what it does about one link. The words it could be worked out from only explain; they are no part
 * of the chance. */
export function chanceLine(chance: LinkChance, now: number, through: readonly string[] = []): string {
  const { manages, between } = chance;
  const unsure = between[1] - between[0] > UNSURE;
  const expected = unsure ? 'Hard to say whether you’d know it' : `You’d know it ${share(manages)}`;
  const help = through.length ? ` · could be worked out from ${through.join(', ')}` : '';
  return `${expected}: ${reason(chance, now)}${help}`;
}
