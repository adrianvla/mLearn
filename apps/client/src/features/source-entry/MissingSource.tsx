import { useState } from 'react';
import { View } from 'react-native';
import type { SourceAnchor } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row, Stack } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { useRuntime } from '../../bootstrap/RuntimeProvider';

export const isSourceMissing = (cause: unknown) => cause instanceof RuntimeError && cause.code === 'source_missing';

const noun: Record<SourceAnchor['locator']['kind'], string> = { document: 'Book', video: 'Video', image: 'Page', message: 'Message' };

/** A source captured on another device: find the same file here, or continue without it. */
export function MissingSource({ anchor, onLocated, onSkip }: {
  readonly anchor: SourceAnchor;
  readonly onLocated: () => void;
  readonly onSkip: () => void;
}) {
  const host = useRuntime();
  const [state, setState] = useState<'idle' | 'locating' | 'different' | 'failed'>('idle');
  const video = anchor.locator.kind === 'video';
  async function locate() {
    if (!host.available) return;
    setState('locating');
    let path: string | null = null;
    try {
      path = video ? await host.media.pick(false) : await host.documents.pick();
      if (!path) { setState('idle'); return; }
      const opened = video ? (await host.client.openSource(path, anchor.packageId)).source
        : (await host.client.openDocument(path, anchor.packageId)).source;
      if (opened.id === anchor.sourceId) onLocated();
      else setState('different');
    } catch {
      setState('failed');
    } finally {
      if (path) {
        const picked = path;
        void (video ? host.media.releasePicked(picked) : host.documents.releasePicked(picked)).catch(() => {
          // The host clears its own selection copies when it next starts.
        });
      }
    }
  }
  const name = noun[anchor.locator.kind];
  return <View testID="missing-source"><Stack>
    <Text accessibilityRole="alert">{`${name} not found on this device`}</Text>
    {state === 'different' ? <Text muted variant="detail">{`That file is a different ${name.toLowerCase()}. Choose the original.`}</Text> : null}
    {state === 'failed' ? <Text muted variant="detail">That file couldn’t be opened.</Text> : null}
    <Row>
      <Button label="Locate" busy={state === 'locating'} disabled={!host.available || state === 'locating'} onPress={() => void locate()} />
      <Button label="Skip" variant="quiet" disabled={state === 'locating'} onPress={onSkip} />
    </Row>
  </Stack></View>;
}
