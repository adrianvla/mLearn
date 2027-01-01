import { useEffect, useState } from 'react';
import type { MediaTrack, SourceRecord, SourceWindow } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { Button } from '@mlearn/ui/button';
import { FailureNotice } from '@mlearn/ui/failure-notice';
import { Row } from '@mlearn/ui/layout';
import { Select } from '@mlearn/ui/select';
import { Text } from '@mlearn/ui/text';
import { failure, type Failure } from '../failure';

/** A track by its name and its language, said once where the name is that of the language. */
function label({ name, language, ordinal }: MediaTrack, read: (said: Phrase) => string): Said {
  if (!language) return name || text('track.number', { number: ordinal + 1 });
  const ofLanguage = text('track.language', { language });
  return !name || name === read(ofLanguage) ? ofLanguage : text('track.namedLanguage', { name, language });
}
const unavailable = {
  image_subtitles: text('track.arePictures'),
  unsupported_codec: text('track.unsupported'),
} as const;

export function MediaTracks({ client, source, busy, playerAudioTracks, onChange }: {
  readonly client: RuntimeClient;
  readonly source: SourceRecord;
  readonly busy: boolean;
  /** How many audio tracks the player itself can switch between. */
  readonly playerAudioTracks: number;
  readonly onChange: (operation: (client: RuntimeClient) => Promise<SourceWindow>, reanalyze?: boolean) => unknown;
}) {
  const read = useTexts();
  const [tracks, setTracks] = useState<readonly MediaTrack[] | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  useEffect(() => {
    let active = true;
    setTracks(null); setError(null);
    client.sourceTracks(source.id).then(value => { if (active) setTracks(value); })
      .catch((cause: unknown) => { if (active) setError(failure(cause, text('track.lost'))); });
    return () => { active = false; };
  }, [client, source.id, source.mediaRevision, reload]);

  if (error) return <FailureNotice message={error.message} detail={error.detail}>
    <Button label={text('action.retry')} accessibilityLabel={text('track.retry')} variant="secondary" onPress={() => setReload(value => value + 1)} />
  </FailureNotice>;
  if (!tracks) return <Text variant="caption" muted accessibilityLiveRegion="polite">{text('track.loading')}</Text>;
  const audio = tracks.filter(track => track.kind === 'audio');
  const subtitles = tracks.filter(track => track.kind === 'subtitles');
  const switchable = playerAudioTracks >= audio.length;
  const selected = source.audioTrack ?? audio.find(track => track.default)?.ordinal ?? 0;
  return <>
    {audio.length > 1 ? <>
      <Text>{text('track.audio')}</Text>
      <Select label={text('track.audio')} value={String(selected)} disabled={busy || !switchable}
        options={audio.map(track => ({ value: String(track.ordinal), label: label(track, read) }))}
        onValueChange={value => void onChange(next => next.setAudioTrack(source.id, Number(value)))} />
      {!switchable ? <Text variant="caption" muted>{text('track.notSwitchable')}</Text> : null}
    </> : null}
    {subtitles.length ? <>
      <Text>{text('track.subtitles')}</Text>
      {subtitles.map(track => <Row key={track.number}>
        <Text>{label(track, read)}</Text>
        {track.availability === 'available'
          ? <Button label={text('track.use')} accessibilityLabel={text('track.useSubtitles', { track: label(track, read) })} variant="secondary" size="compact" disabled={busy}
            onPress={() => void onChange(next => next.attachEmbeddedSubtitles(source.id, track.number), true)} />
          : <Text variant="caption" muted>{unavailable[track.availability]}</Text>}
      </Row>)}
    </> : null}
  </>;
}
