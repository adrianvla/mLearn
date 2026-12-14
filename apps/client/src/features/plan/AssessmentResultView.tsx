import { useCallback, useState } from 'react';
import { View } from 'react-native';
import { useFocusEffect } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { AssessmentItemOutcome, AssessmentResult, TargetPracticeItem } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Panel, Row, Section } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Badge, type BadgeState } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';
import { Limits } from './Coverage';
import { duration } from './limits';

const outcomeBadge: Record<AssessmentItemOutcome, { readonly label: string; readonly state: BadgeState }> = {
  correct: { label: 'Correct', state: 'positive' }, incorrect: { label: 'Missed', state: 'negative' },
  late: { label: 'After time', state: 'warning' }, unanswered: { label: 'Unanswered', state: 'neutral' },
};
const progressLabel: Record<AssessmentResult['progress'], string> = {
  in_progress: 'In progress', finished: 'Finished', ended: 'Ended early',
};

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
      (cause: unknown) => { if (live) setError(failure(cause, 'The assessment result couldn’t be loaded.')); });
    return () => { live = false; };
  }, [client, sessionId, attempt]));
  const gaps = result?.sections.flatMap(section => section.items.filter(item => item.outcome !== 'correct')
    .map(item => ({ packageId: result.query.packageId, packageRevision: result.packageRevision,
      targetId: item.targetId, capabilities: [section.capability], source: null }))) ?? [];
  async function practise() {
    setPending(true); setError(null);
    try { await onPractice(gaps); } catch (cause) { setError(failure(cause, 'Practice couldn’t be started.')); }
    finally { setPending(false); }
  }
  return <Panel testID="assessment-result">
    <Row>
      <Button label="Back to Plan" icon="arrowLeft" variant="quiet" size="compact" onPress={onClose} />
      <Text variant="section" accessibilityRole="header">{result?.label ?? 'Assessment result'}</Text>
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label="Retry" variant="secondary" onPress={() => setAttempt(value => value + 1)} />
    </FailureNotice> : null}
    {result ? <>
      <Text variant="caption" muted>{progressLabel[result.progress]} · {duration(result.elapsedSeconds)} active
        {result.timeLimitSeconds !== null ? ` of ${duration(result.timeLimitSeconds)}` : ''}
        {result.pausedSeconds ? ` · ${duration(result.pausedSeconds)} paused` : ''}</Text>
      {result.sections.map(section => {
        const correct = section.items.filter(item => item.outcome === 'correct').length;
        return <Section key={section.section} title={section.label}>
          <Text testID={`assessment-section-${section.section}`}>{correct} of {section.items.length} correct
            {section.met === null ? '' : section.met ? ' · pass mark met' : ' · pass mark not met'}</Text>
          <View style={styles.items}>
            {section.items.map(item => <View key={item.targetId} style={styles.item}>
              <Text selectable>{item.label}</Text>
              <Badge variant="label" {...outcomeBadge[item.outcome]} />
            </View>)}
          </View>
        </Section>;
      })}
      {result.progress !== 'in_progress' ? gaps.length
        ? <Button label={`Practise ${gaps.length} missed ${gaps.length === 1 ? 'item' : 'items'}`} busy={pending}
          disabled={pending} onPress={() => void practise()} />
        : <Text>Every item was answered correctly.</Text> : null}
      <Limits limits={result.limits} title="What this result can’t tell you" testID="assessment-limits" />
    </> : null}
  </Panel>;
}

const styles = StyleSheet.create(theme => ({
  items: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.small, paddingTop: theme.spacing.small },
  item: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny },
}));
