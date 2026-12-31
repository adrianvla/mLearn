import { useCallback } from 'react';
import { View } from 'react-native';
import { useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { LearningAction } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Panel } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { useLearnerRead } from './useLearnerRead';

const labels: Record<LearningAction['kind'], string> = {
  resume: 'Resume learning session',
  review: 'Review',
  read: 'Continue reading',
  watch: 'Continue watching',
  conversation: 'Reopen conversation',
  defer: 'Nothing to do right now',
};

/** The one thing worth doing next, as the chooser of Review sees it, on Home and in Plan. */
export function NextStep({ client, packageId, outcomeId, goalRevision = 0, origin }: {
  readonly client: RuntimeClient; readonly packageId: string; readonly outcomeId: string | null;
  /** A saved goal changes what is worth doing. */
  readonly goalRevision?: number;
  readonly origin: 'home' | 'plan';
}) {
  const router = useRouter();
  const read = useCallback((signal: AbortSignal) => client.learningDecision(packageId, outcomeId, signal)
    .then(value => ({ value: value.action, ready: !value.gettingReady })), [client, packageId, outcomeId, goalRevision]);
  const next = useLearnerRead(client, read, 'A next action couldn’t be found.');
  function open(action: LearningAction) {
    switch (action.kind) {
      case 'resume': router.push({ pathname: '/review', params: { sessionId: action.sessionId, origin } }); break;
      case 'review': router.push({ pathname: '/review', params: { activity: 'start', packageId, origin } }); break;
      case 'read': router.push({ pathname: '/reader', params: { id: action.sourceId } }); break;
      case 'watch': router.push({ pathname: '/watch', params: { id: action.sourceId } }); break;
      case 'conversation': router.push({ pathname: '/messenger', params: { id: action.conversationId } }); break;
      case 'defer': break;
    }
  }
  // Until everything is worked out, having nothing to do is no answer yet.
  const action = next.gettingReady && next.value?.kind === 'defer' ? null : next.value;
  return <Panel testID="learning-next-action">
    <Text variant="section" accessibilityRole="header">Next</Text>
    {next.problem ? <View style={styles.step}><FailureNotice size="bar" message={next.problem.message}>
      <Button label="Retry" accessibilityLabel="Retry the next action" variant="secondary" size="compact" onPress={next.retry} />
    </FailureNotice></View> : <View style={styles.step}>
      <View style={styles.what} accessibilityLiveRegion="polite">
        {/* Deferring is a state, not an action: it reads as a sentence, never as an activity title. */}
        {action ? <Text variant={action.kind === 'defer' ? 'body' : 'listTitle'} muted={action.kind === 'defer'}>{labels[action.kind]}</Text>
          : <Text muted>Getting ready…</Text>}
        {action && 'title' in action ? <Text variant="caption" muted numberOfLines={1}>{action.title}</Text> : null}
      </View>
      {action && action.kind !== 'defer' ? <Button label="Open activity" size="compact" onPress={() => open(action)} /> : null}
    </View>}
  </Panel>;
}

const styles = StyleSheet.create(theme => ({
  // As high while it waits or fails as with an action and its source, because what lies below may be under a finger.
  step: { flexDirection: 'row', alignItems: 'center', justifyContent: 'space-between', gap: theme.spacing.small,
    minHeight: theme.typography.listTitle.lineHeight + theme.spacing.tiny + theme.typography.caption.lineHeight },
  what: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
}));
