import { useState } from 'react';
import { View } from 'react-native';
import type { SourceAnchor } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { Button } from '@mlearn/ui/button';
import { Row, Stack } from '@mlearn/ui/layout';
import { Text } from '@mlearn/ui/text';
import { text, type Phrase } from '@mlearn/texts';
import { useRuntime } from '../../bootstrap/RuntimeProvider';

export const isSourceMissing = (cause: unknown) => cause instanceof RuntimeError && cause.code === 'source_missing';

const words: Record<SourceAnchor['locator']['kind'], { readonly missing: Phrase; readonly different: Phrase }> = {
  document: { missing: text('source.bookMissing'), different: text('source.otherBook') },
  video: { missing: text('source.videoMissing'), different: text('source.otherVideo') },
  image: { missing: text('source.pageMissing'), different: text('source.otherPage') },
  message: { missing: text('source.messageMissing'), different: text('source.otherMessage') },
};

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
  const { missing, different } = words[anchor.locator.kind];
  return <View testID="missing-source"><Stack>
    <Text accessibilityRole="alert">{missing}</Text>
    {state === 'different' ? <Text muted variant="detail">{different}</Text> : null}
    {state === 'failed' ? <Text muted variant="detail">{text('source.fileNotOpened')}</Text> : null}
    <Row>
      <Button label={text('source.locate')} busy={state === 'locating'} disabled={!host.available || state === 'locating'} onPress={() => void locate()} />
      <Button label={text('source.skip')} variant="quiet" disabled={state === 'locating'} onPress={onSkip} />
    </Row>
  </Stack></View>;
}
