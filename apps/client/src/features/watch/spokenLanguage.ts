import { useEffect, useState } from 'react';
import type { MediaTrack, SourceRecord } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';

/** The audio that plays: what was chosen, else what the film plays by itself. */
export const playing = (audio: readonly MediaTrack[], source: Pick<SourceRecord, 'audioTrack'>): number =>
  source.audioTrack ?? audio.find(track => track.default)?.ordinal ?? 0;

/** The language that the playing track says it speaks. `null`: it says none, or cannot be read. `undefined`: not known yet. */
export function useSpokenLanguage(client: RuntimeClient | null, source: SourceRecord | undefined): string | null | undefined {
  const [language, setLanguage] = useState<string | null>();
  const { id, mediaRevision, audioTrack } = source ?? {};
  useEffect(() => {
    let active = true;
    setLanguage(undefined);
    if (!client || !id) return;
    client.sourceTracks(id).then(tracks => {
      const audio = tracks.filter(track => track.kind === 'audio'), ordinal = playing(audio, { audioTrack: audioTrack ?? null });
      if (active) setLanguage(audio.find(track => track.ordinal === ordinal)?.language ?? null);
    }, () => {
      // The panel of the tracks says what went wrong. Without a language the film counts as heard.
      if (active) setLanguage(null);
    });
    return () => { active = false; };
  }, [client, id, mediaRevision, audioTrack]);
  return language;
}
