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

type Tone = 'content' | 'media';
const people = (count: number) => count <= 1 ? 'Only you so far' : `${count} watching`;

function SessionState({ together, sourceId, tone, onGoTo, onOpenCopy }: {
  readonly together: WatchTogether;
  readonly sourceId: string | null;
  readonly tone: Tone;
  readonly onGoTo: (sourceId: string) => void;
  readonly onOpenCopy?: () => void;
}) {
  const { session, error, pending } = together;
  const buttonVariant = tone === 'media' ? 'media' : 'secondary';
  return <>
    {session?.connection === 'reconnecting' ? <Text tone={tone} variant="caption" accessibilityLiveRegion="polite">Reconnecting…</Text> : null}
    {session?.connection === 'lost' ? <Row>
      <Text tone={tone} variant="caption" accessibilityRole="alert">The connection to the room was lost.</Text>
      <Button label="Rejoin" size="compact" variant={buttonVariant} disabled={pending !== null}
        onPress={() => void together.join(session.roomCode)} />
    </Row> : null}
    {session && session.localSourceId === null ? <Row>
      <Text tone={tone} variant="caption" testID="watch-together-unavailable">
        {`“${session.source.title}” isn’t in your library. Open your own copy of it to watch together.`}</Text>
      {onOpenCopy ? <Button label="Open your copy" size="compact" variant={buttonVariant} onPress={onOpenCopy} /> : null}
    </Row> : null}
    {session?.localSourceId && session.localSourceId !== sourceId ? <Row>
      {sourceId ? <Text tone={tone} variant="caption">{`The room is watching “${session.source.title}”.`}</Text> : null}
      <Button label={`Watch “${session.source.title}”`} size="compact" variant={buttonVariant}
        onPress={() => onGoTo(session.localSourceId ?? '')} />
    </Row> : null}
    {together.needsPlay ? <Text tone={tone} variant="caption" accessibilityRole="alert">Press Play to catch up with the room.</Text> : null}
    {error ? <FailureNotice tone={tone === 'media' ? 'media' : undefined} message={error.message} detail={error.detail} /> : null}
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
    <FailureNotice tone="media" message={together.error.message} detail={together.error.detail} />
  </View> : null;
  return <MediaOverlay variant="synchronization" testID="watch-together" closeLabel="Hide Watch Together"
    focusTarget={focusTarget} onClose={onHide} controls={<>
      <Text tone="media" variant="mediaTitle" muted>Room</Text>
      <Text tone="media" variant="mediaTitle" selectable testID="watch-together-code">{session.roomCode}</Text>
      <Button label={copied ? 'Copied' : 'Copy code'} size="compact" variant="media" tone="info" surface="media"
        onPress={() => void copyText(session.roomCode).then(() => setCopied(true), () => setCopied(false))} />
      <Text tone="media" variant="mediaTitle" testID="watch-together-people">{people(session.participants)}</Text>
      <Button label="Leave room" size="compact" variant="media" tone="negative" surface="media" disabled={together.pending !== null}
        onPress={() => void together.leave()} />
    </>}>
    <View style={styles.state}>
      <SessionState together={together} sourceId={sourceId} tone="media" onGoTo={onGoTo} onOpenCopy={onOpenCopy} />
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
    <Text variant="heading" accessibilityRole="header">Watch together</Text>
    {session ? <Row>
      <Text>{`Room ${session.roomCode} · ${people(session.participants)}`}</Text>
      <Button label="Leave room" variant="secondary" tone="negative" disabled={together.pending !== null} onPress={() => void together.leave()} />
    </Row> : <Row>
      <View style={styles.code}><TextField label="Room code" value={code} onChangeText={setCode} maxLength={20}
        autoCapitalize="characters" autoCorrect={false}
        onSubmitEditing={() => { if (code.trim()) void together.join(code).then(joined => { if (joined?.localSourceId) onGoTo(joined.localSourceId); }); }} /></View>
      <Button label="Join room" variant="secondary" busy={together.pending === 'join'}
        disabled={!code.trim() || together.pending !== null}
        onPress={() => void together.join(code).then(joined => { if (joined?.localSourceId) onGoTo(joined.localSourceId); })} />
    </Row>}
    <SessionState together={together} sourceId={null} tone="content" onGoTo={onGoTo} />
  </View>;
}

const styles = StyleSheet.create(theme => ({
  state: { gap: theme.spacing.tiny, paddingTop: theme.spacing.tiny, maxWidth: 520 },
  failure: { maxWidth: 420 },
  join: { gap: theme.spacing.small, paddingTop: theme.spacing.medium, ...divider(theme, 'top') },
  code: { flexGrow: 1, flexBasis: 180 },
}));
