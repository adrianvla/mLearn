import { useEffect, useState } from 'react';
import type { AuthoredMediaId } from '@mlearn/contracts';
import { useRuntime } from '../../bootstrap/RuntimeProvider';

/** The pictures of the people on screen, ready to draw. Only those are held; a picture that cannot be read is absent. */
export function useCharacterPictures(ids: readonly AuthoredMediaId[]): ReadonlyMap<AuthoredMediaId, string> {
  const host = useRuntime();
  const [loaded, setLoaded] = useState<ReadonlyMap<AuthoredMediaId, string>>(new Map());
  const wanted = JSON.stringify([...new Set(ids)].sort());
  useEffect(() => {
    if (!host.available) return;
    let active = true;
    const shown: AuthoredMediaId[] = JSON.parse(wanted);
    setLoaded(previous => new Map([...previous].filter(([id]) => shown.includes(id))));
    for (const id of shown.filter(value => !loaded.has(value))) {
      host.authoredMedia.uri(id).then(uri => {
        if (active) setLoaded(previous => new Map(previous).set(id, uri));
      }, () => { /* The avatar shows the neutral icon for a picture that is absent. */ });
    }
    return () => { active = false; };
  }, [host, wanted]);
  return loaded;
}
