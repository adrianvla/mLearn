import { useEffect, useState } from 'react';
import type { StorageCategory, StorageUsage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Section, SettingRow, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { failure, type Failure } from '../failure';

const categories: Record<StorageCategory, { readonly label: string; readonly description: string }> = {
  review_log: { label: 'Answers', description: 'Each answer you gave' },
  presentation: { label: 'Review sessions', description: 'What each Review showed' },
  traces: { label: 'AI reply records', description: 'How AI replies were produced' },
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

export function StorageHistory({ client }: { readonly client: RuntimeClient }) {
  const [usage, setUsage] = useState<StorageUsage[] | null>(null);
  const [usageError, setUsageError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    const controller = new AbortController();
    setUsageError(null);
    client.storageUsage(controller.signal).then(value => { if (!controller.signal.aborted) setUsage(value); })
      .catch((cause: unknown) => {
        if (!controller.signal.aborted) setUsageError(failure(cause, 'Storage use couldn’t be read.'));
      });
    return () => controller.abort();
  }, [client, reload]);
  return (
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
  );
}
