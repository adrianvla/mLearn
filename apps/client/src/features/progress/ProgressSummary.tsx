import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { CollectionQuery } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { useProgress } from './useProgress';

/** Answer counts for a scope, read from Rust; the same figures head the history list. */
export function ProgressSummary({ scope }: { readonly scope: CollectionQuery | null }) {
  const host = useRuntime();
  const progress = useProgress(host.available ? host.client : null, scope);
  if (!host.available) return null;
  if (progress.error) return <FailureNotice message={progress.error.message} detail={progress.error.detail}>
    <Button label="Retry progress" variant="secondary" size="compact" onPress={progress.retry} />
  </FailureNotice>;
  if (!progress.totals) return <Text muted accessibilityLiveRegion="polite">Loading progress…</Text>;
  const { attempts, assessed, fluent } = progress.totals;
  if (attempts === 0) return <Text muted testID="progress-summary">No answers yet.</Text>;
  return <View style={styles.counts} testID="progress-summary">
    {([['Answers', attempts], ['Assessed', assessed], ['Fluent', fluent]] as const).map(([label, value]) =>
      <View key={label} style={styles.count}>
        <Text variant="section">{value.toLocaleString()}</Text>
        <Text variant="caption" muted>{label}</Text>
      </View>)}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  counts: { flexDirection: 'row', flexWrap: 'wrap', gap: theme.spacing.large },
  count: { gap: theme.spacing.tiny },
}));
