import { useEffect, useState } from 'react';
import type { AuthoredMediaId, Material } from '@mlearn/contracts';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';

const none: readonly AuthoredMediaId[] = [];

/** The files of an item that another device still has to send. They arrive in the background, and an
 * open item shows each one as it comes. */
export function useAwaitedMedia(client: RuntimeClient, item: Material | undefined): readonly AuthoredMediaId[] {
  const [awaited, setAwaited] = useState(item?.awaited ?? none);
  useEffect(() => setAwaited(item?.awaited ?? none), [item]);
  const id = item?.id;
  const waiting = awaited.length > 0;
  useEffect(() => {
    if (!id || !waiting) return;
    const left = new AbortController();
    void follow(client, 'files', () => client.material(id), {
      signal: left.signal,
      told: now => { setAwaited(now.awaited ?? none); return now.awaited?.length ? undefined : 'done'; },
      failed: () => { /* Removed meanwhile: saving says so. The files are still missing here. */ },
    });
    return () => left.abort();
  }, [client, id, waiting]);
  return awaited;
}
