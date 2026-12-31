import type { RuntimeClient } from '@mlearn/runtime-client';
import type { SpeechHost } from '../../bootstrap/RuntimeProvider';

const length = (text: string) => [...text].length;

/** Speaks a text part by part until it ends or `signal` aborts. `heard` counts characters and is null if
 * nothing was played; `cause` is what kept the rest from being prepared. */
export async function speakText({ client, speech, text, voice, signal, onPlaying }: {
  readonly client: Pick<RuntimeClient, 'synthesize'>;
  readonly speech: Pick<SpeechHost, 'play'>;
  readonly text: string;
  readonly voice: string | null;
  readonly signal: AbortSignal;
  readonly onPlaying: () => void;
}): Promise<{ readonly heard: number | null; readonly completed: boolean; readonly cause: unknown }> {
  let heard: number | null = null;
  let rest = text;
  while (rest && !signal.aborted) {
    let part;
    try { part = await client.synthesize(rest, voice); }
    catch (cause) { return { heard, completed: false, cause }; }
    if (signal.aborted) break;
    const playing = speech.play(part.audio, part.mime);
    signal.addEventListener('abort', playing.stop, { once: true });
    if (heard === null) onPlaying();
    const outcome = await playing.done;
    signal.removeEventListener('abort', playing.stop);
    const spoken = length(rest) - length(part.rest);
    heard = (heard ?? 0) + (outcome.completed ? spoken : Math.floor(spoken * outcome.fraction));
    if (!outcome.completed) break;
    rest = part.rest;
  }
  return { heard, completed: !rest, cause: null };
}
