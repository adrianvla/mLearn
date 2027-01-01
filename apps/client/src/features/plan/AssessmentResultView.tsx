import { Fragment, useCallback, useState } from 'react';
import { useFocusEffect } from 'expo-router';
import type { AssessmentItemOutcome, AssessmentResult, TargetPracticeItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Grid, Panel, Row, Section } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Badge, type BadgeState } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { Limits } from './Coverage';
import { duration } from './limits';

const outcomeBadge: Record<AssessmentItemOutcome, { readonly label: Said; readonly state: BadgeState }> = {
  correct: { label: text('assessment.correct'), state: 'positive' }, incorrect: { label: text('assessment.missed'), state: 'negative' },
  late: { label: text('assessment.late'), state: 'warning' }, unanswered: { label: text('assessment.unanswered'), state: 'neutral' },
};
const progressLabel: Record<AssessmentResult['progress'], Phrase> = {
  in_progress: text('assessment.inProgress'), finished: text('assessment.finished'), ended: text('assessment.endedEarly'),
};

function summary(result: AssessmentResult): Phrase {
  const known = { grading: text(result.grading === 'self_graded' ? 'assessment.selfGraded' : 'assessment.checked'), progress: progressLabel[result.progress],
    active: duration(result.elapsedSeconds) };
  const line = result.timeLimitSeconds === null ? text('assessment.summary', known)
    : text('assessment.summaryOf', { ...known, limit: duration(result.timeLimitSeconds) });
  return result.pausedSeconds ? text('assessment.paused', { summary: line, paused: duration(result.pausedSeconds) }) : line;
}

export function AssessmentResultView({ client, sessionId, onPractice, onClose }: {
  readonly client: RuntimeClient;
  readonly sessionId: string;
  readonly onPractice: (items: TargetPracticeItem[]) => Promise<void>;
  readonly onClose: () => void;
}) {
  const [result, setResult] = useState<AssessmentResult | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [pending, setPending] = useState(false);
  const [attempt, setAttempt] = useState(0);
  useFocusEffect(useCallback(() => {
    let live = true;
    setError(null);
    client.assessmentResult(sessionId).then(value => { if (live) setResult(value); },
      (cause: unknown) => { if (live) setError(failure(cause, text('assessment.resultLost'))); });
    return () => { live = false; };
  }, [client, sessionId, attempt]));
  const gaps = result?.sections.flatMap(section => section.items.filter(item => item.outcome !== 'correct')
    .map(item => ({ packageId: result.query.packageId, packageRevision: result.packageRevision,
      targetId: item.targetId, capabilities: [section.capability], source: null }))) ?? [];
  async function practise() {
    setPending(true); setError(null);
    try { await onPractice(gaps); } catch (cause) { setError(failure(cause, text('practice.notStarted'))); }
    finally { setPending(false); }
  }
  return <Panel testID="assessment-result">
    <Row>
      <Button label={text('plan.back')} icon="arrowLeft" variant="quiet" size="compact" onPress={onClose} />
      <Text variant="section" accessibilityRole="header">{result?.label ?? text('assessment.result')}</Text>
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label={text('action.retry')} variant="secondary" onPress={() => setAttempt(value => value + 1)} />
    </FailureNotice> : null}
    {result ? <>
      <Text variant="caption" muted testID="assessment-grading">{summary(result)}</Text>
      {result.sections.map(section => {
        const correct = section.items.filter(item => item.outcome === 'correct').length;
        return <Section key={section.section} title={section.label}>
          <Text testID={`assessment-section-${section.section}`}>{text(section.met === null ? 'assessment.score' : section.met ? 'assessment.scoreMet' : 'assessment.scoreNotMet',
              { correct, all: section.items.length })}</Text>
          <Grid testID={`assessment-items-${section.section}`}>
            {section.items.map(item => <Fragment key={item.targetId}>
              <Text selectable>{item.label}</Text>
              <Badge variant="label" size="compact" {...outcomeBadge[item.outcome]} />
            </Fragment>)}
          </Grid>
        </Section>;
      })}
      {result.progress !== 'in_progress' ? gaps.length
        ? <Button label={text('assessment.practiseMissed', { count: gaps.length })} busy={pending}
          disabled={pending} onPress={() => void practise()} />
        : <Text>{text('assessment.allCorrect')}</Text> : null}
      <Limits limits={result.limits} title={text('assessment.limits')} testID="assessment-limits" />
    </> : null}
  </Panel>;
}
