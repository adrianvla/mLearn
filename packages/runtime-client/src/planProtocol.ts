import type { AssessmentResult, CoverageCounts, EvidenceLimit, GroupCoverage, LearningAction, LearningDecision, LearningOption, PlanGoal, RetrievalPrediction, ScopeCoverage } from '@mlearn/contracts';
import { encodedBytes } from './materialProtocol';
import { isAssessmentQuery, isCalibrationQuery, isDecisionPracticeMode } from './reviewProtocol';

const encoder = new TextEncoder();
const object = (value: unknown): value is Record<string, unknown> =>
  value !== null && typeof value === 'object' && !Array.isArray(value);
const record = (value: unknown, keys: readonly string[]): value is Record<string, unknown> =>
  object(value) && Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key));
const text = (value: unknown, max = 512): value is string =>
  typeof value === 'string' && value.length > 0 && encoder.encode(value).length <= max;
const uint = (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 4294967295;
const list = <T>(value: unknown, max: number, item: (entry: unknown) => entry is T): value is T[] =>
  Array.isArray(value) && value.length <= max && value.every(item);
const nullable = <T>(value: unknown, item: (entry: unknown) => entry is T): value is T | null =>
  value === null || item(value);
const member = <T extends string>(value: unknown, values: readonly T[]): value is T =>
  typeof value === 'string' && (values as readonly string[]).includes(value);
const provenance = ['community_list', 'authored_curriculum', 'assessment_mapping'] as const;
const probability = (value: unknown): value is number => typeof value === 'number' && value >= 0 && value <= 1;
const date = (value: unknown): value is string => typeof value === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(value);
const dailyMinutes = (value: unknown): value is number => uint(value) && value >= 1 && value <= 1440;

function action(value: unknown): value is LearningAction {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'resume': return record(value, ['kind', 'sessionId']) && text(value.sessionId);
    case 'read': case 'watch': return record(value, ['kind', 'sourceId', 'title'])
      && text(value.sourceId) && text(value.title, 2048);
    case 'conversation': return record(value, ['kind', 'conversationId', 'title'])
      && text(value.conversationId) && text(value.title, 2048);
    case 'teach': case 'maintain': return record(value, ['kind', 'mode', 'title'])
      && isDecisionPracticeMode(value.mode) && text(value.title, 1024);
    case 'diagnose': return record(value, ['kind', 'query']) && isCalibrationQuery(value.query);
    case 'defer': return record(value, ['kind']);
    default: return false;
  }
}

function prediction(value: unknown): value is RetrievalPrediction {
  return record(value, ['chance', 'lower', 'upper', 'measurements', 'history'])
    && probability(value.chance) && probability(value.lower) && probability(value.upper)
    && value.lower <= value.chance && value.chance <= value.upper
    && uint(value.measurements) && value.measurements > 0
    && member(value.history, ['retained_replay', 'compatible_checkpoint', 'recent_only']);
}

function option(value: unknown): value is LearningOption {
  return record(value, ['action', 'effortSeconds', 'interruptionSeconds', 'instructionValue', 'informationValue',
    'prediction', 'direction', 'capabilityLabel'])
    && action(value.action) && uint(value.effortSeconds) && uint(value.interruptionSeconds)
    && probability(value.informationValue) && probability(value.instructionValue)
    && nullable(value.prediction, prediction)
    && nullable(value.direction, (direction): direction is NonNullable<LearningOption['direction']> =>
      member(direction, ['written', 'focused', 'audio']))
    && nullable(value.capabilityLabel, (label): label is string => text(label, 256));
}

export function isLearningDecision(value: unknown): value is LearningDecision {
  return record(value, ['predictorVersion', 'policyVersion', 'selected', 'options', 'dailyMinutes',
    'deadline', 'goalLabel', 'learningAvailable'])
    && uint(value.predictorVersion) && uint(value.policyVersion) && uint(value.selected)
    && list(value.options, 8, option) && value.options.length > value.selected
    && new Set(value.options.map(row => row.action.kind)).size === value.options.length
    && value.options.some(row => row.action.kind === 'defer')
    && nullable(value.dailyMinutes, dailyMinutes) && nullable(value.deadline, date)
    && nullable(value.goalLabel, (label): label is string => text(label, 256))
    && typeof value.learningAvailable === 'boolean';
}

export function isPlanGoal(value: unknown): value is PlanGoal {
  return record(value, ['packageId', 'outcomeId', 'groups', 'deadline', 'dailyMinutes', 'revision'])
    && text(value.packageId) && text(value.outcomeId)
    && list(value.groups, 64, (id): id is string => text(id)) && value.groups.length > 0
    && new Set(value.groups).size === value.groups.length
    && nullable(value.deadline, date)
    && nullable(value.dailyMinutes, dailyMinutes)
    && uint(value.revision);
}

function counts(value: unknown): value is CoverageCounts {
  return record(value, ['known', 'inferredKnown', 'inferredUnknown', 'unknown', 'untracked'])
    && [value.known, value.inferredKnown, value.inferredUnknown, value.unknown, value.untracked].every(uint);
}

function group(value: unknown): value is GroupCoverage {
  if (!record(value, ['group', 'label', 'availability', 'targets', 'shared'])
    || !text(value.group) || !text(value.label, 256) || !uint(value.targets) || !uint(value.shared)
    || value.shared > value.targets || !object(value.availability)) return false;
  const availability = value.availability;
  switch (availability.state) {
    case 'available': return record(availability, ['state']);
    case 'unavailable': {
      if (!record(availability, ['state', 'reason']) || !object(availability.reason) || value.targets !== 0) return false;
      const reason = availability.reason;
      return reason.kind === 'not_in_catalog' ? record(reason, ['kind'])
        : reason.kind === 'unsupplied' && record(reason, ['kind', 'reason']) && text(reason.reason);
    }
    default: return false;
  }
}

function limit(value: unknown): value is EvidenceLimit {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'not_official': return record(value, ['kind', 'provenance']) && member(value.provenance, provenance);
    case 'no_success_condition': case 'self_graded': return record(value, ['kind']);
    case 'unavailable_group': return record(value, ['kind', 'group', 'label']) && text(value.group) && text(value.label, 256);
    case 'claims_are_not_measurements': case 'unmeasured': case 'late_not_scored': case 'unanswered':
      return record(value, ['kind', 'count']) && uint(value.count);
    case 'sample': return record(value, ['kind', 'drawn', 'pool', 'section'])
      && uint(value.drawn) && uint(value.pool) && value.drawn <= value.pool && text(value.section, 256);
    case 'no_pass_mark': return record(value, ['kind', 'section']) && text(value.section, 256);
    case 'package': return record(value, ['kind', 'text']) && text(value.text, 2048);
    default: return false;
  }
}

export function isScopeCoverage(value: unknown): value is ScopeCoverage {
  return record(value, ['packageId', 'packageRevision', 'outcomeId', 'groups', 'distinctTargets',
    'overlappingTargets', 'requirements', 'assessments', 'limits'])
    && text(value.packageId) && text(value.packageRevision) && text(value.outcomeId)
    && list(value.groups, 64, group) && uint(value.distinctTargets) && uint(value.overlappingTargets)
    && value.overlappingTargets <= value.distinctTargets
    && list(value.requirements, 64, (row): row is ScopeCoverage['requirements'][number] =>
      record(row, ['requirement', 'label', 'capability', 'counts', 'unavailableGroups'])
      && text(row.requirement) && text(row.label, 256) && text(row.capability) && counts(row.counts)
      && list(row.unavailableGroups, 64, (id): id is string => text(id)))
    && list(value.assessments, 64, (row): row is ScopeCoverage['assessments'][number] =>
      record(row, ['assessment', 'label', 'timeLimitSeconds', 'grading', 'checkedOptions', 'items', 'unavailable'])
      && text(row.assessment) && text(row.label, 256) && nullable(row.timeLimitSeconds, uint)
      && nullable(row.checkedOptions, (value): value is number => uint(value) && value >= 2 && value <= 8)
      && member(row.grading, ['self_graded', 'validated']) && uint(row.items)
      && nullable(row.unavailable, (reason): reason is string => text(reason, 1024)))
    && list(value.limits, 256, limit) && encodedBytes(value) <= 524288;
}

export function isAssessmentResult(value: unknown): value is AssessmentResult {
  return record(value, ['sessionId', 'query', 'label', 'packageRevision', 'grading', 'feedback',
    'timeLimitSeconds', 'elapsedSeconds', 'pausedSeconds', 'progress', 'sections', 'limits'])
    && text(value.sessionId) && isAssessmentQuery(value.query) && text(value.label, 256)
    && typeof value.packageRevision === 'string'
    && member(value.grading, ['self_graded', 'validated'])
    && member(value.feedback, ['answer_after_each_response', 'after_completion'])
    && nullable(value.timeLimitSeconds, uint) && uint(value.elapsedSeconds) && uint(value.pausedSeconds)
    && member(value.progress, ['in_progress', 'finished', 'ended'])
    && list(value.sections, 16, (section): section is AssessmentResult['sections'][number] =>
      record(section, ['section', 'label', 'capability', 'pool', 'minimumCorrect', 'met', 'items'])
      && text(section.section) && text(section.label, 256) && text(section.capability) && uint(section.pool)
      && nullable(section.minimumCorrect, uint)
      && nullable(section.met, (met): met is boolean => typeof met === 'boolean')
      && list(section.items, 64, (item): item is AssessmentResult['sections'][number]['items'][number] =>
        record(item, ['targetId', 'label', 'outcome']) && text(item.targetId) && text(item.label, 1024)
        && member(item.outcome, ['correct', 'incorrect', 'late', 'unanswered'])))
    && list(value.limits, 256, limit);
}
