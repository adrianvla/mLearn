import type { WatchTogetherSession } from '@mlearn/contracts';
import { follow, type NextChange } from '@mlearn/runtime-client';

// Whether the learner created or joined a party in this app. Until then no screen reads session
// state, so a surface the learner never used for Watch Together does no work and reports nothing.
let entered = false;
export const enterSession = () => { entered = true; };
export const leaveSession = () => { entered = false; };

type SessionClient = NextChange & { readonly watchTogetherState: () => Promise<WatchTogetherSession | null> };

/**
 * Follows the Rust-owned session until the returned stop (screen unfocused or unmounted). Nothing is
 * read before the learner entered a party, and an answer without a session ends the following.
 */
export function followSessionState(client: SessionClient, handlers: {
  readonly state: (next: WatchTogetherSession | null) => void;
  readonly failed: (cause: unknown) => void;
  readonly recovered: () => void;
}): () => void {
  if (!entered) return () => undefined;
  const left = new AbortController();
  void follow(client, 'watch_together', () => client.watchTogetherState(), {
    signal: left.signal,
    told: session => {
      if (!session) leaveSession();
      handlers.state(session);
      return session ? undefined : 'done';
    },
    failed: handlers.failed,
    recovered: handlers.recovered,
  });
  return () => left.abort();
}
