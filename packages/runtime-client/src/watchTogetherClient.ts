import type { Request, Response, WatchTogetherCommand, WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError } from './errors';
import { isPlaybackRate } from './sourceProtocol';

const object = (v: unknown): v is Record<string, unknown> => v !== null && typeof v === 'object' && !Array.isArray(v);
const text = (v: unknown, max: number): v is string => typeof v === 'string' && v.length <= max;
const uint = (v: unknown): v is number => typeof v === 'number' && Number.isInteger(v) && v >= 0 && v <= 4294967295;

function isSharedPlayback(v: unknown): boolean {
  return object(v) && uint(v.revision) && typeof v.playing === 'boolean' && uint(v.positionMs)
    && isPlaybackRate(v.playbackRate) && typeof v.own === 'boolean';
}

export function isWatchTogetherSession(v: unknown): v is WatchTogetherSession {
  return object(v) && text(v.inviteCode, 16) && typeof v.hosting === 'boolean'
    && ['connected', 'reconnecting', 'lost'].includes(String(v.connection)) && uint(v.participants)
    && object(v.source) && text(v.source.contentRevision, 128) && text(v.source.title, 1024) && uint(v.source.durationMs)
    && (v.localSourceId === null || text(v.localSourceId, 256))
    && (v.playback === null || isSharedPlayback(v.playback));
}

/** Session reads and playback changes bypass the ordinary queue: they must not wait behind source work. */
export function createWatchTogetherClient(request: (request: Request) => Promise<Response>,
  direct: (request: Request) => Promise<Response>) {
  const malformed = () => new RuntimeError('protocol', 'Malformed Watch Together response.');
  async function run(command: WatchTogetherCommand, send: (request: Request) => Promise<Response>) {
    const response = await send({ type: 'watch_together', command });
    if (response.type !== 'watch_together' || response.session !== null && !isWatchTogetherSession(response.session))
      throw malformed();
    return response.session;
  }
  async function required(command: WatchTogetherCommand, send: (request: Request) => Promise<Response>) {
    const session = await run(command, send);
    if (!session) throw malformed();
    return session;
  }
  return {
    createWatchTogether: (sourceId: string) => required({ action: 'create', sourceId }, request),
    joinWatchTogether: (inviteCode: string) => required({ action: 'join', inviteCode }, request),
    publishWatchTogether: (playing: boolean, positionMs: number, playbackRate: number) =>
      required({ action: 'publish', playing, positionMs: Math.max(0, Math.round(positionMs)), playbackRate }, direct),
    watchTogetherState: () => run({ action: 'state' }, direct),
    async leaveWatchTogether() { await run({ action: 'leave' }, direct); },
  };
}
