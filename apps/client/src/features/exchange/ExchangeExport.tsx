import { useRef, useState, useEffect } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangeExportFormat, ExchangeExported } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import type { Failure } from '../failure';
import { exchangeFailure } from './copy';

const formats: readonly { value: ExchangeExportFormat; label: Phrase; file: Said }[] = [
  { value: 'mlearn_archive', label: text('exchange.archive'), file: text('exchange.archiveFile') },
  { value: 'anki_package', label: text('exchange.ankiDeck'), file: 'mLearn.apkg' },
  { value: 'anki_collection', label: text('exchange.ankiCollection'), file: 'mLearn.colpkg' },
];

export function ExchangeExport({ client, host }: { readonly client: RuntimeClient; readonly host: ExchangeHost }) {
  const read = useTexts();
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
      const path = await host.pickDestination(read(chosen.file));
      if (!path) return;
      const exported = await client.exportExchange(path, format);
      if (alive.current) setResult(exported);
    } catch (cause) {
      if (alive.current) setError(exchangeFailure(cause, text('exchange.notExported')));
    } finally { if (alive.current) setBusy(false); }
  }

  return <View style={styles.root}>
    <SegmentedControl value={format} options={formats.map(({ value, label }) => ({ value, label }))}
      onValueChange={value => { setFormat(value as ExchangeExportFormat); setResult(null); }} />
    <Text variant="detail" muted>{format === 'mlearn_archive'
      ? text('exchange.archiveHelp')
      : text('exchange.ankiHelp')}</Text>
    <View style={styles.action}>
      <Button label={text('exchange.exportMaterial')} icon="send" variant="secondary" busy={busy} disabled={busy} onPress={() => void save()} />
    </View>
    {result ? <Text variant="detail" tone="success" accessibilityLiveRegion="polite">
      {text('exchange.exported', { items: text('exchange.itemCount', { count: result.items }),
        media: text('exchange.mediaFiles', { count: result.media }), reviews: text('exchange.pastReviews', { count: result.reviews }) })}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.compact, minWidth: 0 },
  action: { alignItems: 'flex-start' },
}));
