import type { ChanceBasis, LinkChance } from '@mlearn/contracts';
import { text, type Phrase } from '@mlearn/texts';

const DAY = 86_400_000;
/** Half of the scale: a chance that can lie anywhere says nothing. */
const UNSURE = 0.5;
/** After this many days it is the time that explains a low chance. */
const LONG_AGO = 30;
/** Why nothing the learner did counts for the chance. */
const UNPROVEN: Record<Exclude<ChanceBasis, 'answers'>, Phrase> = {
  usual: text('chance.notAsked'),
  worked_out: text('chance.workedOut'),
  unproven: text('chance.unproven'),
};

function share(manages: number): Phrase {
  const often = Math.round(manages * 10);
  return often >= 10 ? text('chance.nearlyAlways') : often <= 0 ? text('chance.hardlyEver') : text('chance.often', { times: often });
}

function daysSince(at: number, now: number): number {
  return Math.max(0, Math.floor((now - at) / DAY));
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
function reason(chance: LinkChance, now: number): Phrase {
  const { manages, basis, answers, misses, last } = chance;
  if (basis !== 'answers') return UNPROVEN[basis];
  const whole = Math.max(1, Math.round(answers));
  const missed = Math.min(whole, Math.round(misses));
  const isLow = manages < 0.5;
  const often = text('chance.missedOf', { missed, all: whole });
  if (!last) return isLow && missed ? often : text('chance.answers', { count: whole });
  const { at } = last;
  if (last.said) return text(last.got === 'right' ? 'chance.saidKnown' : 'chance.saidUnknown', { at });
  if (last.got === 'wrong') return text(isMostlyRight(chance) && !isLow ? 'chance.mostlyRight' : 'chance.missed', { at });
  return isLow && daysSince(at, now) < LONG_AGO && missed ? often
    : text(last.got === 'right' ? 'chance.right' : last.got === 'shaky' ? 'chance.shaky' : 'chance.part', { at });
}

/** Why mLearn believes what it does about one link. The words it could be worked out from only explain; they are no part
 * of the chance. */
export function chanceLine(chance: LinkChance, now: number, through: readonly string[] = []): Phrase {
  const { manages, between } = chance;
  const unsure = between[1] - between[0] > UNSURE;
  const fresh = freshMiss(chance, now);
  const line = fresh ? text('chance.fresh', { at: fresh.at })
    : text('chance.line', { expected: unsure ? text('chance.unsure') : share(manages), why: reason(chance, now) });
  return through.length ? text('chance.helped', { line, words: through }) : line;
}
