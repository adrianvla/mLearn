import { useCallback, useState } from 'react';
import { useFocusEffect, useRouter } from 'expo-router';
import type { LearningAction, LearningDecision } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Panel, Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';

const labels: Record<LearningAction['kind'], string> = {
  resume: 'Resume learning session',
  review: 'Review',
  read: 'Continue reading',
  watch: 'Continue watching',
  conversation: 'Reopen conversation',
  defer: 'Nothing to do right now',
};

export function NextAction({ client, packageId, outcomeId, goalRevision }: {
  readonly client: RuntimeClient; readonly packageId: string; readonly outcomeId: string | null;
  readonly goalRevision: number;
}) {
  const router = useRouter();
  const [decision, setDecision] = useState<LearningDecision | null>(null);
  const [problem, setProblem] = useState<Failure | null>(null);
  const [attempt, setAttempt] = useState(0);
  const [starting, setStarting] = useState(false);
  useFocusEffect(useCallback(() => {
    const controller = new AbortController();
    const { signal } = controller;
    setDecision(null);
    setProblem(null);
    void (async () => {
      try {
        let value = await client.learningDecision(packageId, outcomeId, signal);
        if (!signal.aborted) setDecision(value);
        while (value.gettingReady && !signal.aborted) {
          await client.learnerReady(signal);
          value = await client.learningDecision(packageId, outcomeId, signal);
          if (!signal.aborted) setDecision(value);
        }
      } catch (cause) {
        if (!signal.aborted) setProblem(failure(cause, 'A next action couldn’t be found.'));
      }
    })();
    return () => controller.abort();
  }, [client, packageId, outcomeId, goalRevision, attempt]));

  async function start(action: LearningAction) {
    setStarting(true);
    setProblem(null);
    try {
      const openSession = (sessionId: string) =>
        router.push({ pathname: '/review', params: { sessionId, origin: 'plan' } });
      switch (action.kind) {
        case 'resume': openSession(action.sessionId); break;
        case 'review': openSession((await client.review(client.prepareReviewStart({ kind: 'continuous' }))).session.id); break;
        case 'read': router.push({ pathname: '/reader', params: { id: action.sourceId } }); break;
        case 'watch': router.push({ pathname: '/watch', params: { id: action.sourceId } }); break;
        case 'conversation': router.push({ pathname: '/messenger', params: { id: action.conversationId } }); break;
        case 'defer': break;
      }
    } catch (cause) {
      setProblem(failure(cause, 'This activity couldn’t be opened.'));
    } finally { setStarting(false); }
  }

  const action = decision?.action;
  return <Panel testID="learning-next-action">
    <Text variant="section" accessibilityRole="header">Next action</Text>
    {problem ? <FailureNotice message={problem.message} detail={problem.detail}>
      <Button label="Refresh next action" variant="secondary" onPress={() => setAttempt(value => value + 1)} />
    </FailureNotice> : null}
    {!problem && (!decision || decision.gettingReady) ? <Text accessibilityLiveRegion="polite" muted>Getting ready…</Text> : null}
    {action && !(decision?.gettingReady && action.kind === 'defer') ? <>
      {/* Deferring is a state, not an action: it reads as a sentence, never as an activity title. */}
      <Text variant={action.kind === 'defer' ? 'body' : 'listTitle'} muted={action.kind === 'defer'}
        accessibilityLiveRegion="polite">{labels[action.kind]}</Text>
      {'title' in action ? <Text variant="caption" muted>{action.title}</Text> : null}
      {action.kind === 'defer' ? null : <Row>
        <Button label="Open activity" disabled={starting} onPress={() => void start(action)} />
      </Row>}
    </> : null}
  </Panel>;
}
