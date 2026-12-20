import { useRef, useState, useEffect } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeExportFormat, ExchangeExported } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import type { Failure } from '../failure';
import { exchangeFailure, words } from './copy';

const formats: readonly { value: ExchangeExportFormat; label: string; file: string }[] = [
  { value: 'mlearn_archive', label: 'mLearn archive', file: 'mLearn Material.zip' },
  { value: 'anki_package', label: 'Anki deck', file: 'mLearn.apkg' },
  { value: 'anki_collection', label: 'Anki collection', file: 'mLearn.colpkg' },
];

export function ExchangeExport({ client, host }: { readonly client: RuntimeClient; readonly host: ExchangeHost }) {
  const [format, setFormat] = useState<ExchangeExportFormat>('mlearn_archive');
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<ExchangeExported | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const alive = useRef(true);
  useEffect(() => { alive.current = true; return () => { alive.current = false; }; }, []);

  async function save() {
    const chosen = formats.find(item => item.value === format)!;
    setBusy(true); setError(null); setResult(null);
    try {
      const path = await host.pickDestination(chosen.file);
      if (!path) return;
      const exported = await client.exportExchange(path, format);
      if (alive.current) setResult(exported);
    } catch (cause) {
      if (alive.current) setError(exchangeFailure(cause, 'The export wasn’t saved. Nothing was written; try again.'));
    } finally { if (alive.current) setBusy(false); }
  }

  return <View style={styles.root}>
    <SegmentedControl value={format} options={formats.map(({ value, label }) => ({ value, label }))}
      onValueChange={value => { setFormat(value as ExchangeExportFormat); setResult(null); }} />
    <Text variant="detail" muted>{format === 'mlearn_archive'
      ? 'Keeps Material, media, origins, past reviews and imported word knowledge.'
      : 'Phrase, reading, meaning, context, notes, examples and media, with past card reviews.'}</Text>
    <View style={styles.action}>
      <Button label="Export Material" icon="send" busy={busy} disabled={busy} onPress={() => void save()} />
    </View>
    {result ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">
      {result.knowledge
        ? `Exported ${result.items} items, ${result.media} media files, ${result.reviews} past reviews and knowledge for ${words(result.knowledge)}.`
        : `Exported ${result.items} items, ${result.media} media files and ${result.reviews} past reviews.`}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.compact, minWidth: 0 },
  action: { alignItems: 'flex-start' },
}));
