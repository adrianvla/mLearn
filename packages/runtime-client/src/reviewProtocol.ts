import type { AssessmentDraw, AssessmentQuery, AuthoredPracticePreview, CalibrationQuery, ChoiceOption, ChoiceRequest, MixUpGuess, MixUpQuestion, PracticeItem, Response, ResponseSpec, ReviewCapture, ReviewCommand, ReviewConditions, ReviewEncounter, ReviewGrade, ReviewMode, ReviewProbe, ReviewSession, ReviewSubject, ReviewTask, ScaffoldKind, TargetPracticeItem, TaskResponse, CheckResult, Written, TypedGuess } from '@mlearn/contracts';
import { isGot } from './knowledgeProtocol';
import { encodedBytes } from './materialProtocol';
import { isSourceAnchor } from './sourceProtocol';
import { isCollectionFilter } from './collectionProtocol';

const encoder = new TextEncoder();
function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}
function record(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  return object(value)
    && Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value, key));
}
const text = (value: unknown, max = 512): value is string =>
  typeof value === 'string' && value.length > 0 && encoder.encode(value).length <= max;
const uint = (value: unknown): value is number =>
  typeof value === 'number' && Number.isInteger(value) && value >= 0 && value <= 4294967295;
const positive = (value: unknown): value is number => uint(value) && value > 0;
export function isReviewSubject(value: unknown): value is ReviewSubject & Record<string, unknown> {
  if (!object(value)) return false;
  if (Object.hasOwn(value, 'targetId')) {
    return text(value.targetId) && !value.targetId.includes('\0') && !Object.hasOwn(value, 'materialId')
      && !Object.hasOwn(value, 'materialRevision');
  }
  return text(value.materialId) && !value.materialId.includes('\0') && positive(value.materialRevision);
}
const nullable = (value: unknown, guard: (item: unknown) => boolean) => value === null || guard(value);
function list<T>(value: unknown, max: number, guard: (item: unknown) => item is T): value is T[] {
  return Array.isArray(value) && value.length <= max && value.every(guard);
}
const member = (value: unknown, choices: readonly string[]): value is string =>
  typeof value === 'string' && choices.includes(value);
/** What Review can say was shown beside a question. */
const scaffold = (value: unknown): value is ScaffoldKind =>
  member(value, ['inspector', 'source', 'solution_before', 'shown_again']);
const delivery = (value: unknown): value is string =>
  member(value, ['not_required', 'pending', 'started', 'completed', 'interrupted', 'failed']);
export function isReviewConditions(value: unknown): value is ReviewConditions {
  return record(value, ['revealed', 'timesShown', 'scaffolds', 'delivery'])
    && typeof value.revealed === 'boolean' && uint(value.timesShown)
    && list(value.scaffolds, 4, scaffold) && new Set(value.scaffolds).size === value.scaffolds.length
    && delivery(value.delivery);
}
export function isReviewGrade(value: unknown): value is ReviewGrade {
  return record(value, ['targetId', 'quality', 'way', 'easy']) && text(value.targetId, 256)
    && nullable(value.quality, item => member(item, ['missed', 'struggled', 'fluent']))
    && member(value.way, ['remembered', 'worked_out', 'lucky']) && typeof value.easy === 'boolean'
    && (!value.easy || value.quality === 'fluent');
}
const link = (value: unknown): value is string => text(value);
function target(value: unknown): value is ReviewEncounter['targets'][number] {
  return record(value, ['id', 'label', 'mnemonic', 'link', 'ability']) && text(value.id, 512) && text(value.label, 256)
    && nullable(value.mnemonic, item => typeof item === 'string' && encoder.encode(item).length <= 16384)
    && link(value.link) && nullable(value.ability, text);
}
/** The fields that are only there if a text has a named writing. */
const present = (value: unknown, names: readonly string[]) => object(value) ? names.filter(name => Object.hasOwn(value, name)) : [];
const writing = (value: unknown): value is string => text(value, 35);
const written = (value: unknown) => list(value, 32, (part): part is Written => record(part, ['from', 'to', 'writing'])
  && uint(part.from) && uint(part.to) && part.from <= part.to && writing(part.writing));
const drawn = (value: unknown) => list(value, 8, writing);
function authoredProbe(value: unknown): value is ReviewProbe {
  return record(value, ['id', 'contractVersion', 'direction', 'cue', 'answer', 'targets', 'givenAway', 'requiredMedia',
    ...present(value, ['cueWriting', 'answerWriting'])])
    && (value.cueWriting === undefined || writing(value.cueWriting))
    && (value.answerWriting === undefined || written(value.answerWriting))
    && text(value.id, 256) && value.contractVersion === 1
    && member(value.direction, ['written', 'focused', 'audio']) && text(value.cue, 16384)
    && text(value.answer, 16384) && list(value.targets, 32, target) && value.targets.length > 0
    && new Set(value.targets.map(item => item.id)).size === value.targets.length
    && list(value.givenAway, 512, link) && nullable(value.requiredMedia, text);
}
export function isAuthoredPracticePreview(value: unknown): value is AuthoredPracticePreview {
  return record(value, ['materialId', 'materialRevision', 'packageRevision', 'fingerprint', 'probes'])
    && text(value.materialId) && positive(value.materialRevision) && text(value.packageRevision)
    && text(value.fingerprint, 64) && /^[a-f0-9]{64}$/.test(value.fingerprint)
    && list(value.probes, 8, authoredProbe) && value.probes.length > 0
    && new Set(value.probes.map(item => item.id)).size === value.probes.length;
}
function practiceItem(value: unknown): value is PracticeItem {
  return record(value, ['materialId', 'source']) && text(value.materialId)
    && nullable(value.source, isSourceAnchor);
}
export function isAssessmentQuery(value: unknown): value is AssessmentQuery {
  return record(value, ['packageId', 'outcomeId', 'assessmentId', 'checked'])
    && text(value.packageId) && text(value.outcomeId) && text(value.assessmentId) && typeof value.checked === 'boolean';
}
/** One package revision, one tested capability per item and no item drawn twice. */
export function isAssessmentDraws(value: unknown, packageId: string): value is AssessmentDraw[] {
  if (!list(value, 16, (draw): draw is AssessmentDraw => record(draw, ['section', 'items', 'choices'])
    && text(draw.section) && list(draw.items, 64, targetPracticeItem) && draw.items.length > 0
    && list(draw.choices, 64, choiceRequest) && (draw.choices.length === 0 || draw.choices.length === draw.items.length))
    || value.length === 0) return false;
  const items = value.flatMap(draw => draw.items);
  return items.every(item => item.packageId === packageId && item.source === null && item.capabilities.length === 1
    && item.packageRevision === items[0]?.packageRevision)
    && new Set(items.map(item => item.targetId)).size === items.length;
}
function choiceRequest(value: unknown): value is ChoiceRequest {
  return record(value, ['seed', 'distractors']) && uint(value.seed)
    && list(value.distractors, 7, (id): id is string => text(id)) && value.distractors.length > 0
    && new Set(value.distractors).size === value.distractors.length;
}
function targetPracticeItem(value: unknown): value is TargetPracticeItem {
  return record(value, ['packageId', 'packageRevision', 'targetId', 'capabilities', 'source'])
    && text(value.packageId) && text(value.packageRevision) && text(value.targetId)
    && list(value.capabilities, 32, (item): item is string => text(item)) && value.capabilities.length > 0
    && new Set(value.capabilities).size === value.capabilities.length
    && nullable(value.source, isSourceAnchor);
}
export function isCalibrationQuery(value: unknown): value is CalibrationQuery {
  return record(value, ['packageId', 'capability', 'filter', 'limit'])
    && text(value.packageId) && !value.packageId.includes('\0')
    && text(value.capability) && !value.capability.includes('\0')
    && positive(value.limit) && value.limit <= 32
    && isCollectionFilter(value.filter) && encodedBytes(value) <= 262144;
}
function responseSpec(value: unknown): value is ResponseSpec {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'self_report': return record(value, ['kind']);
    case 'typed_text': return record(value, ['kind', 'maxBytes'])
      && positive(value.maxBytes) && value.maxBytes <= 2048;
    case 'choice_id': return record(value, ['kind', 'options'])
      && list(value.options, 8, (item): item is ChoiceOption =>
        record(item, ['id', 'label', ...present(item, ['writing'])]) && text(item.id, 256) && text(item.label, 2048)
        && (item.writing === undefined || writing(item.writing)))
      && value.options.length >= 2
      && new Set(value.options.map(option => option.id)).size === value.options.length;
    default: return false;
  }
}
function taskResponse(value: unknown): value is TaskResponse {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'typed_text': return record(value, ['kind', 'text'])
      && typeof value.text === 'string' && value.text.length <= 2048 && encoder.encode(value.text).length <= 2048;
    case 'choice_id': return record(value, ['kind', 'id']) && text(value.id, 256);
    default: return false;
  }
}
function task(value: unknown): value is ReviewTask {
  return record(value, ['responseSpec', 'attribution', 'limitations'])
    && responseSpec(value.responseSpec)
    && text(value.attribution, 4096) && text(value.limitations, 4096);
}
function checked(value: unknown): value is CheckResult {
  return record(value, ['parts'])
    && list(value.parts, 32, (part): part is CheckResult['parts'][number] =>
      record(part, ['id', 'got', 'reason']) && text(part.id, 512)
      && isGot(part.got)
      && typeof part.reason === 'string' && encoder.encode(part.reason).length <= 256)
    && value.parts.length > 0
    && new Set(value.parts.map(part => part.id)).size === value.parts.length;
}
export function isReviewCapture(value: unknown): value is ReviewCapture {
  return record(value, ['id', 'response', 'conditions', 'feedback'])
    && text(value.id) && taskResponse(value.response) && isReviewConditions(value.conditions)
    && nullable(value.feedback, checked);
}
function responseMatchesTask(specification: ResponseSpec, response: TaskResponse): boolean {
  switch (specification.kind) {
    case 'self_report': return false;
    case 'typed_text': return response.kind === 'typed_text'
      && encoder.encode(response.text).length <= specification.maxBytes;
    case 'choice_id': return response.kind === 'choice_id'
      && specification.options.some(option => option.id === response.id);
  }
}
const language = (value: object) => 'packageId' in value && text(value.packageId) ? ['packageId'] : [];
function mode(value: unknown): value is ReviewMode {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'continuous': return record(value, ['kind', ...language(value)]);
    case 'finite': return record(value, ['kind', 'limit', ...language(value)]) && positive(value.limit) && value.limit <= 128;
    case 'authored_practice': return record(value, ['kind', 'materialId', 'materialRevision', 'packageRevision', 'fingerprint'])
      && text(value.materialId) && !value.materialId.includes('\0') && positive(value.materialRevision)
      && text(value.packageRevision) && text(value.fingerprint, 64) && /^[a-f0-9]{64}$/.test(value.fingerprint);
    case 'practice': return record(value, ['kind', 'items']) && list(value.items, 128, practiceItem)
      && value.items.length > 0 && new Set(value.items.map(item => item.materialId)).size === value.items.length;
    case 'target_practice': return record(value,
      Object.hasOwn(value, 'scaffolds') ? ['kind', 'items', 'scaffolds'] : ['kind', 'items'])
      && (value.scaffolds === undefined || list(value.scaffolds, 2,
        item => item === 'inspector' || item === 'source')
        && new Set(value.scaffolds).size === value.scaffolds.length)
      && list(value.items, 128, targetPracticeItem) && value.items.length > 0
      && new Set(value.items.map(item => JSON.stringify([item.packageId, item.targetId]))).size === value.items.length;
    case 'collection_practice': return record(value, ['kind', 'selectionId', 'capabilities'])
      && text(value.selectionId, 128) && list(value.capabilities, 32, item => text(item))
      && value.capabilities.length > 0 && new Set(value.capabilities).size === value.capabilities.length;
    case 'assessment': return record(value, ['kind', 'query', 'sections']) && isAssessmentQuery(value.query)
      && isAssessmentDraws(value.sections, value.query.packageId);
    case 'calibration': {
      if (!record(value, ['kind', 'query', 'items']) || !isCalibrationQuery(value.query)
        || !list(value.items, 32, targetPracticeItem) || !value.items.length
        || value.items.length > value.query.limit) return false;
      const query = value.query;
      const revision = value.items[0]?.packageRevision;
      return value.items.every(item => item.packageId === query.packageId && item.packageRevision === revision
        && item.source === null && item.capabilities.length === 1 && item.capabilities[0] === query.capability)
        && new Set(value.items.map(item => item.targetId)).size === value.items.length;
    }
    default: return false;
  }
}
function encounter(value: unknown): value is ReviewEncounter {
  const fields = ['id', 'workId', 'packageId', 'packageVersion',
    'packageRevision', 'probeId', 'probeContractVersion', 'direction', 'cue', 'answer', 'targets',
    'givenAway', 'requiredMedia', 'source', 'conditions', 'correction', ...present(value, ['cueWriting', 'answerWriting'])];
  if (object(value) && Object.hasOwn(value, 'task')) fields.push('task');
  if (object(value) && Object.hasOwn(value, 'capture')) fields.push('capture');
  if (object(value) && Object.hasOwn(value, 'kept')) fields.push('kept');
  if (object(value) && Object.hasOwn(value, 'targetId')) fields.push('targetId');
  else fields.push('materialId', 'materialRevision');
  if (!record(value, fields)
    || !text(value.id) || !text(value.workId) || !isReviewSubject(value)
    || !text(value.packageId) || !text(value.packageVersion) || !text(value.packageRevision)
    || !text(value.probeId, 256) || value.probeContractVersion !== 1
    || !member(value.direction, ['written', 'focused', 'audio']) || !text(value.cue, 16384)
    || !nullable(value.answer, item => text(item, 16384))
    || value.cueWriting !== undefined && !writing(value.cueWriting)
    || value.answerWriting !== undefined && (value.answer === null || !written(value.answerWriting))
    || !list(value.targets, 32, target) || !value.targets.length || !list(value.givenAway, 512, link)
    || !nullable(value.requiredMedia, text) || !nullable(value.source, isSourceAnchor)
    || typeof value.correction !== 'boolean'
    || !isReviewConditions(value.conditions)
    || value.task !== undefined && !task(value.task)
    || value.capture !== undefined && !isReviewCapture(value.capture)
    || value.correction !== (value.kept !== undefined) || value.kept !== undefined && !list(value.kept, 32, isReviewGrade)) return false;
  const conditions = value.conditions;
  if (conditions.revealed !== (value.answer !== null)
    || value.correction && !conditions.revealed
    || new Set(value.targets.map(row => row.id)).size !== value.targets.length) return false;
  const tested = value.targets.map(row => row.link);
  if (new Set(tested).size !== tested.length || value.givenAway.some(item => tested.includes(item))) return false;
  if ('targetId' in value && (value.task === undefined
    || value.targets.some(row => row.ability === null))) return false;
  const captured = value.capture;
  const specification = value.task;
  const targets = value.targets;
  if (captured !== undefined) {
    if (specification === undefined || !responseMatchesTask(specification.responseSpec, captured.response)
      || captured.conditions.timesShown > conditions.timesShown
      || captured.conditions.revealed && !conditions.revealed
      || captured.conditions.scaffolds.some(item => !conditions.scaffolds.includes(item))
      || (captured.feedback !== null) !== conditions.revealed) return false;
    if (captured.feedback !== null
      && (captured.feedback.parts.length !== targets.length
        || captured.feedback.parts.some(part => !targets.some(target => target.id === part.id)))) return false;
  }
  return value.direction === 'audio'
    ? value.requiredMedia !== null && conditions.delivery !== 'not_required'
    : value.requiredMedia === null && conditions.delivery === 'not_required';
}
const guess = (value: unknown): value is MixUpGuess =>
  record(value, ['link', 'shown', ...present(value, ['sound', 'meaning'])]) && link(value.link) && text(value.shown, 16384)
    && (value.sound === undefined || text(value.sound, 16384)) && (value.meaning === undefined || text(value.meaning, 16384));
function typedGuess(value: unknown): value is TypedGuess {
  if (!object(value) || !text(value.text, 256)) return false;
  switch (value.kind) {
    case 'taken': return record(value, ['kind', 'text', 'guess']) && guess(value.guess);
    case 'offered': return record(value, ['kind', 'text', 'guesses']) && list(value.guesses, 3, guess) && value.guesses.length > 0;
    default: return false;
  }
}
function mixUp(value: unknown): value is MixUpQuestion {
  return record(value, ['encounterId', 'link', 'cue', 'guesses', 'takesText', ...present(value, ['writing', 'answer', 'answerWriting', 'typed'])]) && text(value.encounterId)
    && typeof value.takesText === 'boolean' && (value.typed === undefined || typedGuess(value.typed))
    && (value.answer === undefined || text(value.answer, 32768))
    && (value.answerWriting === undefined || value.answer !== undefined && written(value.answerWriting))
    && (value.writing === undefined || writing(value.writing)) && link(value.link)
    && text(value.cue, 32768)
    && list(value.guesses, 4, guess)
    && value.guesses.length > 0;
}
export function isReviewSession(value: unknown): value is ReviewSession {
  const fields = ['id', 'revision', 'mode', 'state', 'completed', 'total', 'encounter', 'canUndo', 'message'];
  if (object(value) && Object.hasOwn(value, 'mixUp')) fields.push('mixUp');
  if (object(value) && Object.hasOwn(value, 'end')) fields.push('end');
  if (!record(value, fields) || value.mixUp !== undefined && !mixUp(value.mixUp)
    || value.end !== undefined && (value.state !== 'complete' || !member(value.end, ['nothing_helps', 'just_seen']))
    || !text(value.id) || !positive(value.revision) || !mode(value.mode)
    || !member(value.state, ['active', 'paused', 'complete', 'unavailable', 'stopped']) || !uint(value.completed)
    || !nullable(value.total, uint) || typeof value.canUndo !== 'boolean'
    || !nullable(value.message, item => text(item, 32768))) return false;
  if (typeof value.total === 'number' && value.completed > value.total) return false;
  const currentEncounter = value.encounter;
  if (currentEncounter !== null && !encounter(currentEncounter)) return false;
  if (value.state === 'stopped' && (!['collection_practice', 'assessment', 'continuous', 'finite'].includes(value.mode.kind)
    || currentEncounter !== null || value.canUndo)) return false;
  switch (value.mode.kind) {
    case 'continuous': return value.total === null;
    case 'finite': return uint(value.total) && value.total <= value.mode.limit;
    case 'authored_practice': return positive(value.total) && value.total <= 8
      && (currentEncounter === null || 'materialId' in currentEncounter
        && currentEncounter.materialId === value.mode.materialId
        && currentEncounter.materialRevision === value.mode.materialRevision
        && currentEncounter.packageRevision === value.mode.packageRevision
        && currentEncounter.task === undefined && currentEncounter.capture === undefined
        && currentEncounter.conditions.scaffolds.includes('source'));
    case 'practice': return uint(value.total) && value.total >= value.mode.items.length
      && value.total <= value.mode.items.length * 8
      && (currentEncounter === null || 'materialId' in currentEncounter
        && value.mode.items.some(item => item.materialId === currentEncounter.materialId));
    case 'target_practice': return uint(value.total) && value.total >= value.mode.items.length
      && value.total <= value.mode.items.length * 8
      && (currentEncounter === null || 'targetId' in currentEncounter
        && (value.mode.scaffolds ?? []).every(item => currentEncounter.conditions.scaffolds.includes(item)
          && (currentEncounter.capture === undefined || currentEncounter.capture.conditions.scaffolds.includes(item)))
        && value.mode.items.some(item => item.targetId === currentEncounter.targetId
          && item.packageId === currentEncounter.packageId
          && item.packageRevision === currentEncounter.packageRevision
          && currentEncounter.targets.every(row => row.ability !== null
            && item.capabilities.includes(row.ability))));
    case 'calibration': {
      const items = value.mode.items;
      return uint(value.total) && value.total >= items.length && value.total <= items.length * 8
        && (value.state !== 'complete' || currentEncounter === null && value.completed === value.total)
        && (currentEncounter === null || 'targetId' in currentEncounter && currentEncounter.source === null
          && items.some(item => item.targetId === currentEncounter.targetId
            && item.packageId === currentEncounter.packageId
            && item.packageRevision === currentEncounter.packageRevision
            && currentEncounter.targets.every(row => row.ability !== null && item.capabilities.includes(row.ability))));
    }
    case 'assessment': {
      const items = value.mode.sections.flatMap(draw => draw.items);
      return value.total === items.length
        && (value.state !== 'complete' || currentEncounter === null && value.completed === value.total)
        && (currentEncounter === null || 'targetId' in currentEncounter && currentEncounter.source === null
          && currentEncounter.conditions.scaffolds.length === 0
          && items.some(item => item.targetId === currentEncounter.targetId
            && item.packageId === currentEncounter.packageId
            && item.packageRevision === currentEncounter.packageRevision
            && currentEncounter.targets.every(row => row.ability !== null && item.capabilities.includes(row.ability))));
    }
    case 'collection_practice': {
      const capabilities = value.mode.capabilities;
      return (value.total === null
      || uint(value.total) && value.total >= value.completed)
      && (value.state !== 'complete' || value.total === value.completed)
      && (currentEncounter === null || 'targetId' in currentEncounter
        && currentEncounter.conditions.scaffolds.includes('source')
        && (currentEncounter.capture === undefined || currentEncounter.capture.conditions.scaffolds.includes('source'))
        && currentEncounter.targets.every(row => row.ability !== null
          && capabilities.includes(row.ability)));
    }
  }
}
function mutation(value: unknown) {
  return record(value, ['commandId', 'sessionId', 'expectedRevision'])
    && text(value.commandId, 128) && text(value.sessionId) && positive(value.expectedRevision);
}
/** Milliseconds after the question appeared. */
function timing(value: unknown) {
  return record(value, ['answered', 'submitted']) && millis(value.answered) && millis(value.submitted)
    && value.answered <= value.submitted;
}
const millis = (value: unknown): value is number => Number.isInteger(value) && Number(value) >= 0 && Number(value) < 2 ** 32;
function response(value: unknown) {
  const fields = ['encounterId', 'grades'];
  if (object(value)) fields.push(...present(value, ['captureId', 'ms', 'drawn']));
  return record(value, fields) && text(value.encounterId)
    && (value.ms === undefined || timing(value.ms))
    && (value.captureId === undefined || text(value.captureId))
    && (value.drawn === undefined || drawn(value.drawn))
    && list(value.grades, 32, isReviewGrade)
    && value.grades.length > 0 && new Set(value.grades.map(row => row.targetId)).size === value.grades.length;
}
export function isReviewCommand(value: unknown): value is ReviewCommand {
  if (!object(value)) return false;
  switch (value.kind) {
    case 'start': return record(value, ['kind', 'start'])
      && record(value.start, ['commandId', 'sessionId', 'mode']) && text(value.start.commandId, 128)
      && text(value.start.sessionId) && mode(value.start.mode);
    case 'next': case 'undo': case 'pause': case 'resume': case 'stop':
      return record(value, ['kind', 'mutation']) && mutation(value.mutation);
    case 'reveal': return record(value, ['kind', 'mutation', 'encounterId', ...present(value, ['drawn'])])
      && (value.drawn === undefined || drawn(value.drawn)) && mutation(value.mutation) && text(value.encounterId);
    case 'delivery': return record(value, ['kind', 'mutation', 'encounterId', 'delivery'])
      && mutation(value.mutation) && text(value.encounterId) && delivery(value.delivery);
    case 'scaffold': return record(value, ['kind', 'mutation', 'encounterId', 'scaffold'])
      && mutation(value.mutation) && text(value.encounterId) && scaffold(value.scaffold);
    case 'capture_response': return record(value, ['kind', 'mutation', 'encounterId', 'response'])
      && mutation(value.mutation) && text(value.encounterId) && taskResponse(value.response);
    case 'mix_up': return record(value, ['kind', 'mutation', 'answer']) && mutation(value.mutation)
      && (record(value.answer, ['kind']) && member(value.answer.kind, ['skip', 'as_written'])
        || record(value.answer, ['kind', 'link']) && value.answer.kind === 'guess' && link(value.answer.link)
        || record(value.answer, ['kind', 'text']) && value.answer.kind === 'text' && text(value.answer.text, 256));
    case 'submit': case 'correct': return record(value, ['kind', 'mutation', 'response'])
      && mutation(value.mutation) && response(value.response);
    default: return false;
  }
}
export type ReviewWireResponse = Extract<Response, { type: 'review' | 'review_session' | 'review_sessions' | 'source_practice' | 'calibration' | 'authored_practice_preview' }>;
export function isReviewResponse(value: unknown): value is ReviewWireResponse {
  if (!object(value) || encodedBytes(value) > 524288) return false;
  switch (value.type) {
    case 'authored_practice_preview': return record(value, ['type', 'preview']) && isAuthoredPracticePreview(value.preview);
    case 'source_practice': return record(value, ['type', 'items'])
      && list(value.items, 128, targetPracticeItem) && value.items.length > 0
      && value.items.every(item => item.source !== null)
      && new Set(value.items.map(item => JSON.stringify([item.packageId, item.targetId]))).size === value.items.length;
    case 'calibration': {
      if (!record(value, ['type', 'items']) || !list(value.items, 32, targetPracticeItem)) return false;
      const items = value.items;
      return items.every(item => item.source === null && item.capabilities.length === 1
        && item.packageId === items[0]?.packageId && item.packageRevision === items[0]?.packageRevision)
        && new Set(items.map(item => item.targetId)).size === items.length;
    }
    case 'review': return record(value, ['type', 'commit'])
      && record(value.commit, ['commandId', 'committedRevision', 'session']) && text(value.commit.commandId, 128)
      && positive(value.commit.committedRevision) && isReviewSession(value.commit.session)
      && value.commit.committedRevision <= value.commit.session.revision;
    case 'review_session': return record(value, ['type', 'session']) && isReviewSession(value.session);
    case 'review_sessions': return record(value, ['type', 'sessions']) && list(value.sessions, 32, isReviewSession)
      && new Set(value.sessions.map(session => session.id)).size === value.sessions.length;
    default: return false;
  }
}
