import { useEffect, useState } from 'react';
import type { AuthoredMediaId, Material } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';

const none: readonly AuthoredMediaId[] = [];

/** The files of an item that another device still has to send. They arrive in the background, so an
 * open item looks again until all of them are here. */
export function useAwaitedMedia(client: RuntimeClient, item: Material | undefined): readonly AuthoredMediaId[] {
  const [awaited, setAwaited] = useState(item?.awaited ?? none);
  const [looked, setLooked] = useState(0);
  useEffect(() => setAwaited(item?.awaited ?? none), [item]);
  const id = item?.id;
  const waiting = awaited.length > 0;
  useEffect(() => {
    if (!id || !waiting) return;
    let active = true;
    const look = setTimeout(() => {
      void client.material(id).then(now => { if (active) setAwaited(now.awaited ?? none); }, () => {
        // Busy, or removed meanwhile: saving says so. The files are still missing here.
      }).finally(() => { if (active) setLooked(value => value + 1); });
    }, 2000);
    return () => { active = false; clearTimeout(look); };
  }, [client, id, waiting, looked]);
  return awaited;
}
