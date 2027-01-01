import { useState } from 'react';
import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import { TextField } from '@mlearn/ui/text-field';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { MediaOverlay } from '@mlearn/ui/media-overlay';
import { Row } from '@mlearn/ui/layout';
import type { WatchTogether } from './useWatchTogether';
import { divider } from '@mlearn/ui/surface';
import { text, type Phrase } from '@mlearn/texts';

const people = (count: number): Phrase => count <= 1 ? text('together.onlyYou') : text('together.watching', { count });

function SessionState({ together, sourceId, onGoTo, onOpenCopy }: {
  readonly together: WatchTogether;
  readonly sourceId: string | null;
  readonly onGoTo: (sourceId: string) => void;
  readonly onOpenCopy?: () => void;
}) {
  const { session, error, pending } = together;
  return <>
    {session?.connection === 'reconnecting' ? <Text variant="caption" accessibilityLiveRegion="polite">{text('together.reconnecting')}</Text> : null}
    {session?.connection === 'lost' ? <Row>
      <Text variant="caption" accessibilityRole="alert">{text('together.lost')}</Text>
      <Button label={text('together.rejoin')} size="compact" variant="secondary" disabled={pending !== null}
        onPress={() => void together.join(session.inviteCode)} />
    </Row> : null}
    {session && session.localSourceId === null ? <Row>
      <Text variant="caption" testID="watch-together-unavailable">
        {text('together.notInLibrary', { title: session.source.title })}</Text>
      {onOpenCopy ? <Button label={text('together.openCopy')} size="compact" variant="secondary" onPress={onOpenCopy} /> : null}
    </Row> : null}
    {session?.localSourceId && session.localSourceId !== sourceId ? <Row>
      {sourceId ? <Text variant="caption">{text('together.othersWatch', { title: session.source.title })}</Text> : null}
      <Button label={text('together.watchTitle', { title: session.source.title })} size="compact" variant="secondary"
        onPress={() => onGoTo(session.localSourceId ?? '')} />
    </Row> : null}
    {together.needsPlay ? <Text variant="caption" accessibilityRole="alert">{text('together.needsPlay')}</Text> : null}
    {error ? <FailureNotice message={error.message} detail={error.detail} /> : null}
  </>;
}

export function WatchTogetherPanel({ together, sourceId, copyText, onHide, onGoTo, onOpenCopy, focusTarget }: {
  readonly together: WatchTogether;
  readonly sourceId: string;
  readonly copyText: (text: string) => Promise<void>;
  readonly onHide: () => void;
  readonly onGoTo: (sourceId: string) => void;
  readonly onOpenCopy: () => void;
  readonly focusTarget?: () => View | null;
}) {
  const [copied, setCopied] = useState(false);
  const session = together.session;
  if (!session) return together.error ? <View style={styles.failure}>
    <FailureNotice message={together.error.message} detail={together.error.detail} />
  </View> : null;
  return <MediaOverlay variant="synchronization" testID="watch-together" closeLabel={text('together.hide')}
    focusTarget={focusTarget} onClose={onHide} controls={<>
      <Text variant="mediaTitle" muted>{text('together.code')}</Text>
      <Text variant="mediaTitle" selectable testID="watch-together-code">{session.inviteCode}</Text>
      <Button label={copied ? text('together.copied') : text('together.copyCode')} size="compact" variant="secondary" tone="info"
        onPress={() => void copyText(session.inviteCode).then(() => setCopied(true), () => setCopied(false))} />
      <Text variant="mediaTitle" testID="watch-together-people">{people(session.participants)}</Text>
      <Button label={text('together.leave')} size="compact" variant="secondary" tone="negative" disabled={together.pending !== null}
        onPress={() => void together.leave()} />
    </>}>
    <View style={styles.state}>
      <SessionState together={together} sourceId={sourceId} onGoTo={onGoTo} onOpenCopy={onOpenCopy} />
    </View>
  </MediaOverlay>;
}

export function JoinWatchTogether({ together, onGoTo }: {
  readonly together: WatchTogether;
  readonly onGoTo: (sourceId: string) => void;
}) {
  const [code, setCode] = useState('');
  const session = together.session;
  return <View style={styles.join}>
    <Text variant="heading" accessibilityRole="header">{text('together.title')}</Text>
    {session ? <Row>
      <Text>{text('together.partyLine', { code: session.inviteCode, people: people(session.participants) })}</Text>
      <Button label={text('together.leave')} variant="secondary" tone="negative" disabled={together.pending !== null} onPress={() => void together.leave()} />
    </Row> : <Row>
      <View style={styles.code}><TextField label={text('together.code')} value={code} onChangeText={setCode} maxLength={20}
        autoCapitalize="characters" autoCorrect={false}
        onSubmitEditing={() => { if (code.trim()) void together.join(code).then(joined => { if (joined?.localSourceId) onGoTo(joined.localSourceId); }); }} /></View>
      <Button label={text('together.join')} variant="secondary" busy={together.pending === 'join'}
        disabled={!code.trim() || together.pending !== null}
        onPress={() => void together.join(code).then(joined => { if (joined?.localSourceId) onGoTo(joined.localSourceId); })} />
    </Row>}
    <SessionState together={together} sourceId={null} onGoTo={onGoTo} />
  </View>;
}

const styles = StyleSheet.create(theme => ({
  state: { gap: theme.spacing.tiny, paddingTop: theme.spacing.tiny, maxWidth: 520 },
  failure: { maxWidth: 420 },
  join: { gap: theme.spacing.small, paddingTop: theme.spacing.medium, ...divider(theme, 'top') },
  code: { flexGrow: 1, flexBasis: 180 },
}));
