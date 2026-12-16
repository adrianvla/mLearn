import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { CollectionQuery, HistoryEntry } from '@mlearn/contracts';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useProgress } from './useProgress';

const purposes = { review: 'Review', practice: 'Practice', calibration: 'Word Sync', assessment: 'Assessment' } as const;
const directions = { written: 'Written', focused: 'Focused', audio: 'Audio' } as const;

function when(entry: HistoryEntry) {
  const date = new Date(entry.at * 1000).toLocaleDateString(undefined, { year: 'numeric', month: 'short', day: 'numeric' });
  if (entry.period.kind === 'detail') return date;
  return entry.period.days === 1 ? date : `Week of ${date}`;
}

function outcome(entry: HistoryEntry) {
  const quality = (name: string) => entry.observations.filter(row => row.quality === name).length;
  return [['fluent', 'fluent'], ['struggled', 'struggled'], ['missed', 'missed']]
    .map(([key, label]) => [quality(key ?? ''), label] as const).filter(([count]) => count > 0)
    .map(([count, label]) => `${count} ${label}`).join(' · ');
}

/** Recent evidence for a scope, newest first. Summarized ranges are flagged; their detail is no longer kept. */
export function ProgressHistory({ scope }: { readonly scope: CollectionQuery | null }) {
  const host = useRuntime();
  const progress = useProgress(host.available ? host.client : null, scope);
  if (!host.available) return null;
  return <View style={styles.list} testID="progress-history">
    {progress.items.map((entry, index) => {
      const summary = entry.period.kind === 'summary';
      return <View key={`${entry.period.kind === 'detail' ? entry.period.attemptId : `${entry.period.days}-${entry.at}-${index}`}`}
        style={styles.entry} testID="progress-entry">
        <View style={styles.heading}>
          <Text>{when(entry)}</Text>
          {summary ? <Badge label="Summary" variant="label" state="neutral" size="compact" /> : null}
        </View>
        <Text variant="caption" muted>
          {[summary ? `${entry.attempts.toLocaleString()} answers` : null, purposes[entry.purpose], directions[entry.direction], outcome(entry) || null]
            .filter(Boolean).join(' · ')}
        </Text>
      </View>;
    })}
    {!progress.pending && !progress.error && !progress.items.length ? <Text muted>No history yet.</Text> : null}
    {progress.pending ? <Text muted accessibilityLiveRegion="polite">Loading history…</Text> : null}
    {progress.error ? <FailureNotice message={progress.error.message} detail={progress.error.detail}>
      <Button label="Retry history" variant="secondary" size="compact" onPress={progress.retry} />
    </FailureNotice> : null}
    {progress.more && !progress.pending ? <View style={styles.more}>
      <Button label="Show earlier history" variant="quiet" size="compact" onPress={progress.loadMore} /></View> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  list: { gap: 0 },
  entry: { paddingVertical: theme.spacing.compact, gap: theme.spacing.tiny, borderBottomWidth: 1, borderColor: theme.colors.border },
  heading: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  more: { alignItems: 'flex-start', paddingTop: theme.spacing.compact },
}));
