import type { ChanceBasis, LearningLine, LearningReport, LearningTrait, LinkChance, LinkChanceQuery, Request } from '@mlearn/contracts';
import { RuntimeError } from './errors';
import { isGot } from './knowledgeProtocol';

const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const number = (value: unknown): value is number => typeof value === 'number' && Number.isFinite(value);
const share = (value: unknown): value is number => number(value) && value >= 0 && value <= 1;
const text = (value: unknown): value is string => typeof value === 'string' && value.length > 0;
const count = (value: unknown): value is number => number(value) && value >= 0;
const bases: Record<ChanceBasis, true> = { answers: true, usual: true, worked_out: true, unproven: true };
const traits: Record<LearningTrait, true> = {
  known_before: true, order_matters: true, holds: true, own_rating_weaker: true,
  haste_weaker: true, rates_high: true, part_help_enough: true, works_out: true,
};

function chance(value: unknown): value is LinkChance {
  return object(value) && text(value.link) && share(value.manages)
    && Array.isArray(value.between) && value.between.length === 2 && value.between.every(share)
    && typeof value.basis === 'string' && Object.hasOwn(bases, value.basis) && count(value.answers) && count(value.misses)
    && (value.last === undefined || object(value.last) && number(value.last.at) && isGot(value.last.got) && typeof value.last.said === 'boolean')
    && (value.worksOut === undefined || share(value.worksOut))
    && Array.isArray(value.through) && value.through.every(text);
}

const point = (value: unknown) => object(value) && number(value.value) && count(value.error);

function line(value: unknown): value is LearningLine {
  return object(value) && typeof value.about === 'string' && Object.hasOwn(traits, value.about)
    && (value.packageId === null || text(value.packageId)) && (value.label === null || text(value.label))
    && point(value.now) && Array.isArray(value.before) && value.before.every(row => point(row) && number(row.at))
    && typeof value.tooLittle === 'boolean';
}

function report(value: unknown): value is LearningReport {
  return object(value) && Array.isArray(value.lines) && value.lines.every(line)
    && (value.pause === null || object(value.pause)
      && number(value.pause.began) && count(value.pause.days) && count(value.pause.forgottenDays));
}

/** What mLearn believes about the learner. `null`: it is still getting ready; ask again after `learnerReady`. */
export function createLearnerClient(request: (command: Request, signal?: AbortSignal) => Promise<unknown>) {
  const malformed = () => new RuntimeError('protocol', 'Malformed learner response.');
  return {
    /** Waits a moment. `false`: still working out what to ask. */
    async learnerReady(signal?: AbortSignal) {
      const reply = await request({ type: 'learner_ready' }, signal);
      if (!object(reply) || reply.type !== 'learner_ready' || typeof reply.ready !== 'boolean') throw malformed();
      return reply.ready;
    },
    /** How likely each link is managed now, in the same order. At most 64 links. */
    async linkChances(query: LinkChanceQuery, signal?: AbortSignal): Promise<LinkChance[] | null> {
      const reply = await request({ type: 'link_chances', query }, signal);
      if (!object(reply) || reply.type !== 'link_chances') throw malformed();
      if (reply.chances === null) return null;
      if (!Array.isArray(reply.chances) || reply.chances.length !== query.links.length
        || !reply.chances.every(chance) || reply.chances.some((row, at) => row.link !== query.links[at]?.link)) throw malformed();
      return reply.chances;
    },
    async learning(signal?: AbortSignal): Promise<LearningReport | null> {
      const reply = await request({ type: 'learning' }, signal);
      if (!object(reply) || reply.type !== 'learning' || reply.report !== null && !report(reply.report)) throw malformed();
      return reply.report;
    },
  };
}
