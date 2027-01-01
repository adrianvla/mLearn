import { useEffect, useState } from 'react';
import type { StorageCategory, StorageUsage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Section, SettingRow, Row } from '@mlearn/ui/layout';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase } from '@mlearn/texts';
import { failure, type Failure } from '../failure';

const categories: Record<StorageCategory, { readonly label: Phrase; readonly description: Phrase }> = {
  presentation: { label: text('storage.reviews'), description: text('storage.reviewsHelp') },
  traces: { label: text('storage.traces'), description: text('storage.tracesHelp') },
  learner: { label: text('place.knowledge'), description: text('storage.knowledgeHelp') },
  material: { label: text('place.material'), description: text('storage.materialHelp') },
  documents: { label: text('storage.documents'), description: text('storage.documentsHelp') },
  conversations: { label: text('storage.conversations'), description: text('storage.conversationsHelp') },
  catalogs: { label: text('storage.words'), description: text('storage.wordsHelp') },
  packages: { label: text('package.many'), description: text('storage.packagesHelp') },
  other: { label: text('storage.other'), description: text('storage.otherHelp') },
};

const units = ['storage.kilobytes', 'storage.megabytes', 'storage.gigabytes'] as const;
function size(bytes: number): Phrase {
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1; }
  return text(units[unit]!, { size: value < 10 ? Math.round(value * 10) / 10 : Math.round(value) });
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
        if (!controller.signal.aborted) setUsageError(failure(cause, text('storage.lost')));
      });
    return () => controller.abort();
  }, [client, reload]);
  return (
    <Section title={text('storage.used')}>
      {usageError ? <FailureNotice message={usageError.message} detail={usageError.detail}>
        <Button label={text('action.retry')} accessibilityLabel={text('storage.retry')} variant="secondary"
          onPress={() => setReload(value => value + 1)} />
      </FailureNotice> : null}
      {!usage && !usageError ? <Text variant="detail" muted>{text('state.loading')}</Text> : null}
      {usage?.filter(row => row.bytes > 0 || row.budgetBytes !== null).map(row =>
        <SettingRow key={row.category} label={categories[row.category].label}
          description={<Text variant="detail" muted>{categories[row.category].description}</Text>}>
          <Row tight>
            {row.overBudget ? <Badge label={text('storage.overLimit')} state="warning" size="compact" /> : null}
            <Text variant="caption" selectable={false}>
              {row.budgetBytes === null ? size(row.bytes) : text('storage.ofLimit', { used: size(row.bytes), limit: size(row.budgetBytes) })}</Text>
          </Row>
        </SettingRow>)}
    </Section>
  );
}
