import { useCallback, useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { StorageCategory, StorageUsage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Badge } from '@mlearn/ui/badge';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { SettingRow } from '@mlearn/ui/layout';
import { Progress } from '@mlearn/ui/progress';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';

const labels: Record<StorageCategory, string> = {
  review_log: 'Review log', presentation: 'Review sessions', traces: 'Conversation details', summaries: 'History summaries',
  archive: 'Archived history', learner: 'Knowledge', material: 'Material', documents: 'Documents',
  conversations: 'Messages', catalogs: 'Word catalogs', packages: 'Language packages', other: 'Other',
};
const units = ['B', 'KB', 'MB', 'GB'] as const;

function size(bytes: number) {
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit++; }
  return `${unit === 0 ? value : value.toFixed(value < 10 ? 1 : 0)} ${units[unit]}`;
}

type Compaction = 'idle' | 'working' | 'failed';
type HistoryMaintenanceCommand = ReturnType<RuntimeClient['prepareHistoryMaintenance']>;

export function StorageSettings({ client }: { readonly client: Pick<RuntimeClient, 'storageUsage' | 'prepareHistoryMaintenance' | 'compactHistory'> }) {
  const [usage, setUsage] = useState<readonly StorageUsage[] | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [state, setState] = useState<Compaction>('idle');
  const [steps, setSteps] = useState(0);
  const [compactError, setCompactError] = useState<Failure | null>(null);
  // One command identity spans every interval and every retry until the compaction reports finished.
  const command = useRef<HistoryMaintenanceCommand | null>(null);
  const alive = useRef(true);
  const running = useRef(false);

  const load = useCallback(async () => {
    try { setUsage(await client.storageUsage()); setError(null); }
    catch (cause) { if (alive.current) setError(failure(cause, 'Storage use couldn’t be loaded.')); }
  }, [client]);
  useEffect(() => { alive.current = true; void load(); return () => { alive.current = false; }; }, [load]);

  async function compact() {
    if (running.current) return;
    running.current = true;
    command.current ??= client.prepareHistoryMaintenance(true);
    setState('working');
    setCompactError(null);
    try {
      for (;;) {
        const result = await client.compactHistory(command.current);
        if (!alive.current) return;
        setSteps(result.intervals);
        if (result.finished) break;
      }
      command.current = null;
      setState('idle');
      await load();
    } catch (cause) {
      if (alive.current) { setCompactError(failure(cause, 'History couldn’t be compacted.')); setState('failed'); }
    } finally { running.current = false; }
  }

  const over = usage?.filter(row => row.overBudget) ?? [];
  return <View style={styles.root}>
    {error ? <FailureNotice message={error.message} detail={error.detail}>
      <Button label="Retry storage" variant="secondary" size="compact" onPress={() => void load()} /></FailureNotice> : null}
    {!usage && !error ? <Text muted accessibilityLiveRegion="polite">Loading storage…</Text> : null}
    {usage?.map(row => <SettingRow key={row.category} label={labels[row.category]} description={row.budgetBytes === null ? undefined
      : <Text variant="detail" muted>Compacts above {size(row.budgetBytes)}</Text>}>
      <View style={styles.amount}>
        {row.overBudget ? <Badge label="Over budget" variant="label" state="warning" size="compact" /> : null}
        <Text testID={`storage-${row.category}`}>{size(row.bytes)}</Text>
      </View>
    </SettingRow>)}
    <SettingRow label="Compact history" description={<Text variant="detail" muted>
      {over.length ? `${over.map(row => labels[row.category]).join(', ')} over budget. Your answers and Knowledge stay as they are.`
        : 'Older detail is summarized or archived. Your answers and Knowledge stay as they are.'}</Text>}>
      <View style={styles.compact}>
        <Button label="Compact now" variant={over.length ? 'primary' : 'secondary'} size="compact" disabled={state === 'working' || !usage}
          onPress={() => void compact()} />
        {state === 'working' ? <View style={styles.progress}>
          <Progress label="Compacting history" value={undefined} />
          <Text variant="detail" muted accessibilityLiveRegion="polite">Compacting · {steps} {steps === 1 ? 'step' : 'steps'}</Text>
        </View> : null}
      </View>
    </SettingRow>
    {compactError ? <FailureNotice message={compactError.message} detail={compactError.detail}>
      <Button label="Retry compacting" variant="secondary" size="compact" onPress={() => void compact()} /></FailureNotice> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.small },
  amount: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  compact: { gap: theme.spacing.small, alignItems: 'flex-start', minWidth: 0 },
  progress: { gap: theme.spacing.tiny, minWidth: 160 },
}));
