import { useCallback, useEffect, useRef, useState } from 'react';
import type { WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError, type RuntimeClient } from '@mlearn/runtime-client';
import { failure, type Failure } from '../failure';

export type PlaybackState = { readonly playing: boolean; readonly positionMs: number };
export type SharedPlayer = {
  readonly sourceId: string;
  readonly rate: number;
  /** The player is paused for the learner's own reasons (inspecting, capturing, a dialog). */
  readonly held: boolean;
  positionMs(): number;
  follow(state: PlaybackState): Promise<boolean>;
};

const READ_MS = 250;
const DRIFT_MS = 1500;
const PUBLISH_SPACING_MS = 100;

const messages: Readonly<Record<string, string>> = {
  watch_together_unavailable: 'Watch Together isn’t available here.',
  watch_together_unreachable: 'Couldn’t reach Watch Together. Try again.',
  room_not_found: 'No room has this code.',
  room_full: 'This room is full.',
  invalid_request: 'Enter the room code you were given.',
};
function together(cause: unknown, fallback: string): Failure {
  const mapped = cause instanceof RuntimeError ? messages[cause.code] : undefined;
  return { ...failure(cause, fallback), ...(mapped ? { message: mapped } : {}) };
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
  const shown = useRef(presented(null));
  const playerRef = useRef(player);
  playerRef.current = player;
  const applied = useRef('');
  const resync = useRef(true);
  const outgoing = useRef<{ next: PlaybackState | null; running: boolean }>({ next: null, running: false });
  const held = player?.held ?? false;
  const sourceId = player?.sourceId ?? null;
  useEffect(() => { if (held) resync.current = true; }, [held]);
  useEffect(() => { resync.current = true; }, [sourceId]);

  const present = useCallback((next: WatchTogetherSession | null) => {
    latest.current = next;
    const key = presented(next);
    if (key !== shown.current) { shown.current = key; setSession(next); }
  }, []);

  const reconcile = useCallback((next: WatchTogetherSession | null) => {
    const shared = next?.playback;
    const current = playerRef.current;
    if (!next || !shared || !current || current.held || next.localSourceId !== current.sourceId) return;
    const key = `${shared.revision}:${shared.own}`;
    const drifted = shared.playing && !shared.own && Math.abs(current.positionMs() - shared.positionMs) > DRIFT_MS;
    const catchUp = resync.current;
    if (key === applied.current && !catchUp && !drifted) return;
    applied.current = key;
    resync.current = false;
    if (shared.own && !catchUp) return;
    void current.follow({ playing: shared.playing, positionMs: shared.positionMs })
      .then(started => setNeedsPlay(!started));
  }, []);

  const inSession = session !== null;
  useEffect(() => {
    if (!client || !focused) return;
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const read = async () => {
      try {
        const next = await client.watchTogetherState();
        if (!live) return;
        present(next);
        reconcile(next);
        if (next) timer = setTimeout(read, READ_MS);
      } catch (cause) {
        if (!live) return;
        if (cause instanceof RuntimeError && cause.code === 'busy') timer = setTimeout(read, READ_MS);
        else setError(together(cause, 'Watch Together stopped responding.'));
      }
    };
    void read();
    return () => { live = false; clearTimeout(timer); };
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
          setError(together(cause, 'Your playback change wasn’t shared. Try again.'));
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
      resync.current = true;
      applied.current = '';
      present(next);
      return next;
    } catch (cause) {
      setError(together(cause, kind === 'create' ? 'Couldn’t start Watch Together.' : 'Couldn’t join the room.'));
      return null;
    } finally { setPending(null); }
  }, [client, present]);

  const leave = useCallback(async () => {
    if (!client) return;
    setPending('leave');
    setError(null);
    try {
      await client.leaveWatchTogether();
      present(null);
      setNeedsPlay(false);
    } catch (cause) {
      setError(together(cause, 'Couldn’t leave the room. Try again.'));
    } finally { setPending(null); }
  }, [client, present]);

  return {
    session, error, pending, needsPlay, publish, leave,
    create: (sourceId: string) => enter('create', value => value.createWatchTogether(sourceId)),
    join: (roomCode: string) => enter('join', value => value.joinWatchTogether(roomCode)),
  };
}

export type WatchTogether = ReturnType<typeof useWatchTogether>;
