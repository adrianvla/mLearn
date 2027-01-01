import { useCallback, useEffect, useState } from 'react';
import { View } from 'react-native';
import { useFocusEffect, useLocalSearchParams, useRouter } from 'expo-router';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangePreview, PluginSummary } from '@mlearn/contracts';
import { Button } from '@mlearn/ui/button';
import { ControlCapsule } from '@mlearn/ui/control-capsule';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { AppShell, Row } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { text } from '@mlearn/texts';
import { useRuntime } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';
import { OneWritingNotice } from '../linguistic';
import { useSourceImport } from '../source-entry';
import { ImportPreview } from './ImportPreview';
import { exchangeFailure } from './copy';
import { packageOptions } from './packageOptions';

/** Bringing cards in from another app: from a file that was dropped or chosen anywhere, or chosen here. */
export function CardsScreen() {
  const host = useRuntime();
  const router = useRouter();
  const touch = useFormFactor() !== 'desktop';
  const { source } = useLocalSearchParams<{ source?: string }>();
  const [plugins, setPlugins] = useState<readonly PluginSummary[] | null>(null);
  const [preview, setPreview] = useState<ExchangePreview | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const files = useSourceImport('', { onStaged: staged => router.setParams({ source: staged }) });

  useFocusEffect(useCallback(() => {
    if (!host.available) return;
    let active = true;
    host.client.snapshot().then(({ installedPlugins }) => { if (active) setPlugins(installedPlugins); },
      (cause: unknown) => { if (active) setError(failure(cause, text('source.languagesLost'))); });
    return () => { active = false; };
  }, [host]));
  useEffect(() => {
    setPreview(null);
    if (!host.available || !source) return;
    const left = new AbortController();
    const { client } = host;
    client.stagedExchange(source, left.signal).then(found => { if (!left.signal.aborted) { setPreview(found); setError(null); } },
      (cause: unknown) => { if (!left.signal.aborted) setError(exchangeFailure(cause, text('exchange.notChecked'))); });
    return () => { left.abort(); void client.releaseExchange(source).catch(() => undefined); };
  }, [host, source]);

  const home = () => router.dismissTo('/');
  const needsLanguage = plugins && !packageOptions(plugins).length;
  return <AppShell capsule={touch ? <ControlCapsule label={text('place.all')}>
    <Button label={text('place.home')} icon="home" iconOnly variant="capsule" size="compact" onPress={home} />
  </ControlCapsule> : undefined} header={{ title: text('cards.title'), note: text('cards.help'),
    ...(touch ? {} : { back: { label: text('place.home'), onPress: home } }) }}>
    <OneWritingNotice><View style={styles.content}>
      {!host.available ? <Text accessibilityRole="alert">{host.reason}</Text> : !host.exchange ? <Text muted>{text('exchange.noImport')}</Text> : <Row>
        <Button label={preview ? text('cards.chooseOther') : text('file.choose')} variant={preview ? 'quiet' : 'primary'} busy={files.opening === 'cards'} disabled={files.busy}
          onPress={() => void files.openCards()} />
        {preview || !files.droppable ? null : <Text muted>{text('cards.orDrop')}</Text>}
      </Row>}
      {needsLanguage ? <Row>
        <Text muted>{text('cards.needsLanguage')}</Text>
        <Button label={text('language.getPackages')} variant="secondary" onPress={() => router.push({ pathname: '/settings', params: { section: 'languages' } })} />
      </Row> : null}
      {files.error ?? error ? <FailureNotice message={(files.error ?? error)!.message} detail={(files.error ?? error)!.detail} /> : null}
      {host.available && preview ? <ImportPreview key={preview.source} client={host.client} preview={preview} packages={plugins ? packageOptions(plugins) : null} /> : null}
    </View></OneWritingNotice>
  </AppShell>;
}

const styles = StyleSheet.create(theme => ({
  content: { width: '100%', maxWidth: 760, gap: theme.spacing.large, minWidth: 0 },
}));
