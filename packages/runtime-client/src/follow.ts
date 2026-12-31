import type { Topic } from '@mlearn/contracts';
import { RuntimeError } from './errors';

/** Answers with the number of changes so far, once it differs from `after` or a moment has passed. */
export type NextChange = { nextChange(topic: Topic, after: number | null): Promise<number> };

/**
 * Reads something, and reads it again each time the runtime says that something about its topic changed, until `told`
 * answers `'done'` or the signal is aborted. A read that fails is told and does not end the waiting: it is read again
 * with the next change, or after a moment without one.
 */
export async function follow<T>(client: NextChange, topic: Topic, read: () => Promise<T>, { told, failed, recovered, signal }: {
  readonly told: (value: T) => 'done' | void;
  readonly failed: (cause: unknown) => void;
  /** The first read after one that was told to have failed. */
  readonly recovered?: () => void;
  readonly signal: AbortSignal;
}): Promise<void> {
  try {
    // Counted before the first read, so a change in between is not missed.
    let seen = await client.nextChange(topic, null);
    let hasFailed = false;
    while (!signal.aborted) {
      let hasRead = true;
      try {
        const value = await read();
        if (signal.aborted) return;
        if (hasFailed) recovered?.();
        hasFailed = false;
        if (told(value) === 'done') return;
      } catch (cause) {
        if (signal.aborted) return;
        hasRead = false;
        if (!(cause instanceof RuntimeError && cause.code === 'busy')) { hasFailed = true; failed(cause); }
      }
      let next: number;
      do next = await client.nextChange(topic, seen);
      while (hasRead && next === seen && !signal.aborted);
      seen = next;
    }
  } catch (cause) {
    if (!signal.aborted) failed(cause);
  }
}
