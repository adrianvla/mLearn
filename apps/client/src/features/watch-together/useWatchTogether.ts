import { useCallback, useEffect, useRef, useState } from 'react';
import type { WatchTogetherSession } from '@mlearn/contracts';
import { failureOf, type RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import { enterSession, followSessionState, leaveSession } from './sessionReads';

export type PlaybackState = { readonly playing: boolean; readonly positionMs: number };
export type SharedPlayer = {
  readonly sourceId: string;
  readonly rate: number;
  positionMs(): number;
  /** Nothing while the player is not there yet; it catches up once it is. */
  follow(state: PlaybackState): Promise<boolean> | null;
};

const DRIFT_MS = 1500;
const PUBLISH_SPACING_MS = 100;

/** What these failures mean while somebody starts or joins a watch party. */
function partyMessage(cause: unknown): Phrase | null {
  const why = failureOf(cause);
  switch (why?.kind) {
    case 'unreachable': return why.why === 'not_here' ? text('together.unavailable') : why.why === 'silent' ? text('together.unreachable') : null;
    case 'missing': return why.what === 'watch_party' ? text('together.noParty') : null;
    case 'too_much': return why.what === 'watch_party' ? text('together.full') : null;
    case 'declined': return text('together.needsCode');
    default: return null;
  }
}
function together(cause: unknown, fallback: Phrase): Failure {
  const message = partyMessage(cause);
  return { ...failure(cause, fallback), ...(message ? { message } : {}) };
}
/** Everything the screen presents; the advancing position alone does not re-render it. */
const presented = (session: WatchTogetherSession | null) =>
  JSON.stringify(session && { ...session, playback: session.playback && { ...session.playback, positionMs: 0 } });

export function useWatchTogether(client: RuntimeClient | null, focused: boolean, player: SharedPlayer | null = null) {
  const [session, setSession] = useState<WatchTogetherSession | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  const [pending, setPending] = useState<'create' | 'join' | 'leave' | null>(null);
  const [needsPlay, setNeedsPlay] = useState(false);
  const latest = useRef<WatchTogetherSession | null>(null);
  const toldAt = useRef(0);
  const shown = useRef(presented(null));
  const playerRef = useRef(player);
  playerRef.current = player;
  const applied = useRef('');
  const resync = useRef(true);
  const outgoing = useRef<{ next: PlaybackState | null; running: boolean }>({ next: null, running: false });
  const sourceId = player?.sourceId ?? null;
  useEffect(() => { resync.current = true; }, [sourceId]);

  const present = useCallback((next: WatchTogetherSession | null) => {
    latest.current = next;
    toldAt.current = performance.now();
    const key = presented(next);
    if (key !== shown.current) { shown.current = key; setSession(next); }
  }, []);

  const reconcile = useCallback((next: WatchTogetherSession | null) => {
    const shared = next?.playback;
    const current = playerRef.current;
    if (!next || !shared || !current || next.localSourceId !== current.sourceId) return;
    const key = `${shared.revision}:${shared.own}`;
    const drifted = shared.playing && !shared.own && Math.abs(current.positionMs() - shared.positionMs) > DRIFT_MS;
    const catchUp = resync.current;
    if (key === applied.current && !catchUp && !drifted) return;
    if (shared.own && !catchUp) { applied.current = key; return; }
    const following = current.follow({ playing: shared.playing, positionMs: shared.positionMs });
    if (!following) return;
    applied.current = key;
    resync.current = false;
    void following.then(started => setNeedsPlay(!started));
  }, []);
  /** The player arrived or moved on: where the party is now follows from where it was. */
  const keepUp = useCallback(() => {
    const told = latest.current;
    if (!told?.playback) return;
    const { playback, source } = told;
    const passed = playback.playing ? (performance.now() - toldAt.current) * playback.playbackRate : 0;
    const positionMs = Math.min(playback.positionMs + passed, source.durationMs || Infinity);
    reconcile({ ...told, playback: { ...playback, positionMs } });
  }, [reconcile]);

  const inSession = session !== null;
  useEffect(() => {
    if (!client || !focused) return;
    return followSessionState(client, {
      state: next => { present(next); reconcile(next); },
      failed: cause => setError(together(cause, text('together.stopped'))),
      recovered: () => setError(null),
    });
  }, [client, focused, inSession, present, reconcile]);

  const publish = useCallback((state: PlaybackState) => {
    const current = latest.current;
    if (!client || !current || current.localSourceId !== playerRef.current?.sourceId) return;
    setNeedsPlay(false);
    const queue = outgoing.current;
    queue.next = state;
    if (queue.running) return;
    queue.running = true;
    void (async () => {
      while (queue.next) {
        const next = queue.next;
        queue.next = null;
        try {
          const shared = await client.publishWatchTogether(next.playing, next.positionMs, playerRef.current?.rate ?? 1);
          applied.current = shared.playback ? `${shared.playback.revision}:${shared.playback.own}` : '';
          present(shared);
        } catch (cause) {
          setError(together(cause, text('together.notShared')));
        }
        if (queue.next) await new Promise(resolve => setTimeout(resolve, PUBLISH_SPACING_MS));
      }
      queue.running = false;
    })();
  }, [client, present]);

  const enter = useCallback(async (kind: 'create' | 'join', run: (client: RuntimeClient) => Promise<WatchTogetherSession>) => {
    if (!client) return null;
    setPending(kind);
    setError(null);
    try {
      const next = await run(client);
      enterSession();
      resync.current = true;
      applied.current = '';
      present(next);
      return next;
    } catch (cause) {
      setError(together(cause, kind === 'create' ? text('together.notStarted') : text('together.notJoined')));
      return null;
    } finally { setPending(null); }
  }, [client, present]);

  const leave = useCallback(async () => {
    if (!client) return;
    setPending('leave');
    setError(null);
    try {
      await client.leaveWatchTogether();
      leaveSession();
      present(null);
      setNeedsPlay(false);
    } catch (cause) {
      setError(together(cause, text('together.notLeft')));
    } finally { setPending(null); }
  }, [client, present]);

  return {
    session, error, pending, needsPlay, publish, leave, keepUp,
    create: (sourceId: string) => enter('create', value => value.createWatchTogether(sourceId)),
    join: (inviteCode: string) => enter('join', value => value.joinWatchTogether(inviteCode)),
  };
}

export type WatchTogether = ReturnType<typeof useWatchTogether>;
