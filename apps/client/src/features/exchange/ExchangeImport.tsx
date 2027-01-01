import { useEffect, useRef, useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { ExchangePreview } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row } from '@mlearn/ui/layout';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { text, type Said } from '@mlearn/texts';
import type { ExchangeHost } from '../../bootstrap/RuntimeProvider';
import type { Failure } from '../failure';
import { ImportPreview } from './ImportPreview';
import { exchangeFailure } from './copy';
import type { LanguageOption } from '../linguistic';

export function ExchangeImport({ client, host, packages, onImported }: {
  readonly client: RuntimeClient; readonly host: ExchangeHost;
  /** The installed languages. Missing while they are loading. */
  readonly packages: readonly LanguageOption<Said>[] | null;
  readonly onImported?: () => void;
}) {
  const [preview, setPreview] = useState<ExchangePreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const picked = useRef<{ source: string | null; release: () => Promise<void> } | null>(null);
  const alive = useRef(true);

  async function release() {
    const current = picked.current;
    picked.current = null;
    if (!current) return;
    if (current.source) await client.releaseExchange(current.source).catch(() => undefined);
    await current.release();
  }
  useEffect(() => { alive.current = true; return () => { alive.current = false; void release(); }; }, [client]);

  async function choose() {
    if (busy) return;
    setBusy(true); setError(null);
    try {
      const chosen = await host.pickSource();
      if (!chosen) return;
      await release();
      picked.current = { source: null, release: chosen.release };
      const value = await client.inspectExchange(chosen.path);
      picked.current.source = value.source;
      if (!alive.current) return;
      setPreview(value);
    } catch (cause) {
      if (alive.current) { setPreview(null); setError(exchangeFailure(cause, text('exchange.notChecked'))); }
    } finally { if (alive.current) setBusy(false); }
  }

  return <View style={styles.root}>
    <Row>
      <Button label={text('exchange.chooseFile')} icon="plus" variant="secondary" busy={busy && !preview} disabled={busy}
        onPress={() => void choose()} />
    </Row>
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
    {preview ? <ImportPreview key={preview.source} client={client} preview={preview} packages={packages} onImported={onImported} /> : null}
  </View>;
}

const styles = StyleSheet.create(theme => ({
  root: { gap: theme.spacing.medium, minWidth: 0 },
}));
