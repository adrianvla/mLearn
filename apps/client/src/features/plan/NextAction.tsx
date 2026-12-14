import { useCallback, useState } from 'react';
import { useFocusEffect, useRouter } from 'expo-router';
import type { LearningAction, LearningDecision, LearningOption, ReviewMode } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { RuntimeError } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Dialog } from '@mlearn/ui/dialog';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Panel, Row, Stack } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';

const labels: Record<LearningAction['kind'], string> = {
  resume: 'Resume learning session',
  read: 'Continue reading',
  watch: 'Continue watching',
  conversation: 'Reopen conversation',
  teach: 'Practise a gap',
  maintain: 'Practise for retention',
  diagnose: 'Check an unmeasured skill',
  defer: 'Defer for now',
};

const reasons: Record<LearningAction['kind'], string> = {
  resume: 'An unfinished session takes priority. Its current question stays as it was.',
  read: 'Return to your saved place without switching to an exercise.',
  watch: 'Return to your saved playback position without switching to an exercise.',
  conversation: 'Read the saved conversation. Reopening it does not contact a provider.',
  teach: 'Recent independent retrieval suggests a gap worth practising.',
  maintain: 'A retrieval exercise could help maintain this skill.',
  diagnose: 'One check could help decide whether this skill needs practice.',
  defer: 'Leave your current work and learning history as they are.',
};

const percent = (value: number) => `${Math.round(value * 100)}%`;

function OptionEvidence({ option, dailyMinutes }: {
  readonly option: LearningOption; readonly dailyMinutes: number | null;
}) {
  const prediction = option.prediction;
  const title = 'title' in option.action ? option.action.title : null;
  const overBudget = dailyMinutes !== null && option.effortSeconds + option.interruptionSeconds > dailyMinutes * 60;
  return <Stack>
    <Text variant="listTitle">{labels[option.action.kind]}{title ? ` · ${title}` : ''}</Text>
    <Text variant="caption">{reasons[option.action.kind]}</Text>
    {prediction ? <>
      <Text variant="caption">{option.capabilityLabel} · {option.direction} cue · {prediction.measurements} independent {prediction.measurements === 1 ? 'response' : 'responses'}</Text>
      <Text variant="caption" testID="decision-estimate">Fluent response estimate: {percent(prediction.chance)} · plausible range {percent(prediction.lower)}–{percent(prediction.upper)}</Text>
      <Text variant="caption" muted>{prediction.history === 'recent_only'
        ? 'Recent compatible responses only; older evidence could not be replayed.'
        : prediction.history === 'compatible_checkpoint'
          ? 'Continued from the saved estimate for this cue.'
          : 'Rebuilt from retained compatible responses.'}</Text>
    </> : option.action.kind === 'diagnose' ? <Text variant="caption" muted>{option.capabilityLabel} · No independent response yet</Text> : null}
    {option.effortSeconds ? <Text variant="caption" muted>
      About {option.effortSeconds} seconds, plus {option.interruptionSeconds} seconds to switch.
      {option.informationValue > 0 ? ' Compared for what the check could tell you.' : ' Compared for possible practice benefit.'}
    </Text> : null}
    {overBudget ? <Text variant="caption">This activity exceeds your Plan time limit.</Text> : null}
  </Stack>;
}

export function NextAction({ client, packageId, outcomeId, goalRevision }: {
  readonly client: RuntimeClient; readonly packageId: string; readonly outcomeId: string | null;
  readonly goalRevision: number;
}) {
  const router = useRouter();
  const [decision, setDecision] = useState<LearningDecision | null>(null);
  const [problem, setProblem] = useState<Failure | null>(null);
  const [details, setDetails] = useState(false);
  const [attempt, setAttempt] = useState(0);
  const [starting, setStarting] = useState(false);
  useFocusEffect(useCallback(() => {
    const controller = new AbortController();
    setDecision(null);
    setProblem(null);
    client.learningDecision(packageId, outcomeId, controller.signal).then(value => {
      if (!controller.signal.aborted) setDecision(value);
    }, (cause: unknown) => {
      if (!controller.signal.aborted) setProblem(failure(cause, 'A next action couldn’t be found.'));
    });
    return () => controller.abort();
  }, [client, packageId, outcomeId, goalRevision, attempt]));
  const selected = decision?.options[decision.selected];

  async function start(action: LearningAction) {
    setStarting(true);
    setProblem(null);
    try {
      const fresh = await client.learningDecision(packageId, outcomeId);
      setDecision(fresh);
      if (JSON.stringify(fresh.options[fresh.selected]?.action) !== JSON.stringify(action)) return;
      const openSession = (sessionId: string) =>
        router.push({ pathname: '/review', params: { sessionId, origin: 'plan' } });
      const study = async (mode: ReviewMode) => openSession((await client.review(client.prepareReviewStart(mode))).session.id);
      switch (action.kind) {
        case 'resume': openSession(action.sessionId); break;
        case 'read': router.push({ pathname: '/reader', params: { id: action.sourceId } }); break;
        case 'watch': router.push({ pathname: '/watch', params: { id: action.sourceId } }); break;
        case 'conversation': router.push({ pathname: '/messenger', params: { id: action.conversationId } }); break;
        case 'teach': case 'maintain': await study(action.mode); break;
        case 'diagnose': {
          const items = await client.calibrationCandidates(action.query);
          if (items.length) await study({ kind: 'calibration', query: action.query, items });
          else throw new RuntimeError('stale_result', 'This skill has already been checked.');
          break;
        }
        case 'defer': break;
      }
    } catch (cause) {
      setProblem(failure(cause, 'This activity couldn’t be opened.'));
    } finally { setStarting(false); }
  }

  return <Panel testID="learning-next-action">
    <Text variant="section" accessibilityRole="header">Next action</Text>
    {problem ? <FailureNotice message={problem.message} detail={problem.detail}>
      <Button label="Refresh next action" variant="secondary" onPress={() => setAttempt(value => value + 1)} />
    </FailureNotice> : null}
    {!decision && !problem ? <Text accessibilityLiveRegion="polite" muted>Checking next action…</Text> : null}
    {decision && selected ? <>
      <Text variant="listTitle" accessibilityLiveRegion="polite">{labels[selected.action.kind]}</Text>
      {'title' in selected.action ? <Text variant="caption" muted>{selected.action.title}</Text> : null}
      <Row>
        {selected.action.kind !== 'defer' ? <Button label="Open activity" disabled={starting}
          onPress={() => void start(selected.action)} /> : null}
        <Dialog open={details} onOpenChange={setDetails} title="Runtime Inspector"
          trigger={<Button label="Why this action?" variant="quiet" />}>
          <OptionEvidence option={selected} dailyMinutes={decision.dailyMinutes} />
          {decision.options.length > 1 ? <Text variant="section" accessibilityRole="header">Alternatives</Text> : null}
          {decision.options.filter(option => option !== selected).map(option =>
            <OptionEvidence key={option.action.kind} option={option} dailyMinutes={decision.dailyMinutes} />)}
          <Text variant="section" accessibilityRole="header">Decision limits</Text>
          {decision.goalLabel ? <Text variant="caption">{decision.goalLabel}</Text> : null}
          {decision.dailyMinutes ? <Text variant="caption">Plan limit: {decision.dailyMinutes} minutes per day</Text> : null}
          {decision.deadline ? <Text variant="caption">Deadline: {decision.deadline}</Text> : null}
          {!decision.learningAvailable ? <Text variant="caption">No supported study tasks in this language package.</Text> : null}
          <Text variant="caption" muted>Estimates use independent responses, not marks, exposure or assisted attempts. The range reflects uncertainty about starting ability, not a measured confidence interval.</Text>
          <Text variant="caption" muted>Practice effects and effort are assumptions. An estimate never records a review result.</Text>
          <Text variant="caption" muted>Predictor {decision.predictorVersion} · Policy {decision.policyVersion}</Text>
        </Dialog>
      </Row>
    </> : null}
  </Panel>;
}
