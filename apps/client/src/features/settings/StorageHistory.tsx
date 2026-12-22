import { useEffect, useRef, useState } from 'react';
import type { HistoryMaintenance, StorageCategory, StorageUsage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Section, SettingRow, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';

const categories: Record<StorageCategory, { readonly label: string; readonly description: string }> = {
  review_log: { label: 'Recent answers', description: 'Each answer from the last 90 days' },
  presentation: { label: 'Review sessions', description: 'What each Review showed' },
  traces: { label: 'AI reply records', description: 'How AI replies were produced' },
  summaries: { label: 'History summaries', description: 'Daily and weekly totals of older answers' },
  archive: { label: 'Archived history', description: 'Older sessions kept for rebuilding Knowledge' },
  learner: { label: 'Knowledge', description: 'What you know and when to review it' },
  material: { label: 'Material', description: 'Items you saved or wrote' },
  documents: { label: 'Books and documents', description: 'Opened books and their pages' },
  conversations: { label: 'Conversations', description: 'Messenger conversations' },
  catalogs: { label: 'Prepared words', description: 'Word lists prepared for each language' },
  packages: { label: 'Language packages', description: 'Installed languages' },
  other: { label: 'Other', description: 'Settings and everything else' },
};

const units = ['KB', 'MB', 'GB'] as const;
function size(bytes: number) {
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1; }
  return `${value.toLocaleString(undefined, { maximumFractionDigits: value < 10 ? 1 : 0 })} ${units[unit]}`;
}

type Compaction =
  | { readonly phase: 'running'; readonly intervals: number }
  | { readonly phase: 'done' }
  | { readonly phase: 'failed'; readonly failure: Failure };

export function StorageHistory({ client }: { readonly client: RuntimeClient }) {
  const [usage, setUsage] = useState<StorageUsage[] | null>(null);
  const [usageError, setUsageError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const [compaction, setCompaction] = useState<Compaction | null>(null);
  // A failed run resumes under the same command, so the runtime continues where it stopped.
  const command = useRef<{ commandId: string; explicit: boolean } | null>(null);
  const mounted = useRef(true);
  useEffect(() => () => { mounted.current = false; }, []);
  useEffect(() => {
    const controller = new AbortController();
    setUsageError(null);
    client.storageUsage(controller.signal).then(value => { if (!controller.signal.aborted) setUsage(value); })
      .catch((cause: unknown) => {
        if (!controller.signal.aborted) setUsageError(failure(cause, 'Storage use couldn’t be read.'));
      });
    return () => controller.abort();
  }, [client, reload]);
  async function compact() {
    if (compaction?.phase === 'running') return;
    command.current ??= client.prepareHistoryMaintenance(true);
    const current = command.current;
    setCompaction({ phase: 'running', intervals: 0 });
    try {
      let result: HistoryMaintenance = await client.compactHistory(current);
      // Each pass moves one more session into summaries; a pass that moves none would never finish.
      while (!result.finished && mounted.current) {
        const before = result.intervals;
        setCompaction({ phase: 'running', intervals: before });
        result = await client.compactHistory(current);
        if (!result.finished && result.intervals <= before) throw new Error('History compaction stopped making progress.');
      }
      if (!mounted.current) return;
      command.current = null;
      setCompaction({ phase: 'done' });
      setReload(value => value + 1);
    } catch (cause) {
      if (mounted.current) setCompaction({ phase: 'failed', failure: failure(cause, 'History wasn’t compacted.') });
    }
  }
  const running = compaction?.phase === 'running';
  return <>
    <Section title="History">
      <SettingRow label="Compact history" description={<Text variant="detail" muted>
        Keeps your Knowledge and totals. Answers older than 90 days become daily and weekly summaries.</Text>}>
        <Button label={compaction?.phase === 'failed' ? 'Retry' : 'Compact history'}
          accessibilityLabel={compaction?.phase === 'failed' ? 'Retry compacting history' : 'Compact history'}
          variant="secondary" disabled={running} onPress={() => void compact()} />
      </SettingRow>
      {compaction?.phase === 'running' ? <Text testID="history-compaction" variant="detail" muted accessibilityLiveRegion="polite">
        {compaction.intervals ? `Compacting… ${compaction.intervals.toLocaleString()} sessions summarised` : 'Compacting…'}</Text> : null}
      {compaction?.phase === 'done' ? <Text testID="history-compaction" variant="detail" muted accessibilityLiveRegion="polite">
        History compacted</Text> : null}
      {compaction?.phase === 'failed' ? <FailureNotice testID="history-compaction" message={compaction.failure.message}
        detail={compaction.failure.detail} /> : null}
    </Section>
    <Section title="Space used">
      {usageError ? <FailureNotice message={usageError.message} detail={usageError.detail}>
        <Button label="Retry" accessibilityLabel="Retry reading storage use" variant="secondary"
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {!usage && !usageError ? <Text variant="detail" muted>Loading…</Text> : null}
      {usage?.filter(row => row.bytes > 0 || row.budgetBytes !== null).map(row =>
        <SettingRow key={row.category} label={categories[row.category].label}
          description={<Text variant="detail" muted>{categories[row.category].description}</Text>}>
          <Row tight>
            {row.overBudget ? <Badge label="Over limit" state="warning" size="compact" /> : null}
            <Text variant="caption" selectable={false}>
              {row.budgetBytes === null ? size(row.bytes) : `${size(row.bytes)} of ${size(row.budgetBytes)}`}</Text>
          </Row>
        </SettingRow>)}
    </Section>
  </>;
}
