import type { AssessmentQuery, PlanGoal, Request } from '@mlearn/contracts';
import { RuntimeError } from './errors';
import { isAssessmentResult, isLearningDecision, isPlanGoal, isScopeCoverage } from './planProtocol';
import { isAssessmentDraws, isAssessmentQuery } from './reviewProtocol';

function field(value: unknown, type: string, key: string): unknown {
  return value !== null && typeof value === 'object' && !Array.isArray(value)
    && Reflect.get(value, 'type') === type ? Reflect.get(value, key) : undefined;
}

export function createPlanClient(request: (command: Request, signal?: AbortSignal) => Promise<unknown>, commandId: () => string) {
  const malformed = (what: string) => new RuntimeError('protocol', `Malformed ${what} response.`);
  const goals = (value: unknown) => {
    const list = field(value, 'plan_goals', 'goals');
    if (!Array.isArray(list) || list.length > 64 || !list.every(isPlanGoal)) throw malformed('Plan');
    return list;
  };
  const scope = (value: PlanGoal) => {
    const copy = structuredClone(value);
    if (!isPlanGoal(copy)) throw new RuntimeError('invalid_request', 'Invalid Plan scope.');
    return copy;
  };
  return {
    async planGoals(signal?: AbortSignal) {
      return goals(await request({ type: 'plan_goals' }, signal));
    },
    async learningDecision(packageId: string, outcomeId: string | null, signal?: AbortSignal) {
      const decision = field(await request({ type: 'learning_decision', packageId, outcomeId }, signal),
        'learning_decision', 'decision');
      if (!isLearningDecision(decision)) throw malformed('learning decision');
      return decision;
    },
    /** `goal.revision` is the stored revision being replaced; 0 creates the scope. */
    async savePlanGoal(goal: PlanGoal) {
      const command = { commandId: commandId(), goal: scope(goal) };
      const saved = field(await request({ type: 'save_plan_goal', command }), 'plan_goal', 'goal');
      if (!isPlanGoal(saved) || saved.packageId !== command.goal.packageId || saved.outcomeId !== command.goal.outcomeId)
        throw malformed('Plan');
      return saved;
    },
    async removePlanGoal(packageId: string, outcomeId: string) {
      return goals(await request({ type: 'remove_plan_goal', commandId: commandId(), packageId, outcomeId }));
    },
    async planCoverage(goal: PlanGoal, signal?: AbortSignal) {
      const draft = scope(goal);
      const coverage = field(await request({ type: 'plan_coverage', goal: draft }, signal), 'plan_coverage', 'coverage');
      if (!isScopeCoverage(coverage) || coverage.packageId !== draft.packageId || coverage.outcomeId !== draft.outcomeId)
        throw malformed('coverage');
      return coverage;
    },
    async prepareAssessment(query: AssessmentQuery, signal?: AbortSignal) {
      const copy = structuredClone(query);
      if (!isAssessmentQuery(copy)) throw new RuntimeError('invalid_request', 'Invalid assessment.');
      const sections = field(await request({ type: 'prepare_assessment', query: copy }, signal), 'assessment', 'sections');
      if (!isAssessmentDraws(sections, copy.packageId)) throw malformed('assessment');
      return sections;
    },
    async assessmentResult(sessionId: string, signal?: AbortSignal) {
      const result = field(await request({ type: 'assessment_result', sessionId }, signal), 'assessment_result', 'result');
      if (!isAssessmentResult(result) || result.sessionId !== sessionId) throw malformed('assessment result');
      return result;
    },
  };
}
