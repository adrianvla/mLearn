import type { WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';

export const SESSION_READ_MS = 250;

// Whether the learner created or joined a room in this app. Until then no screen reads session
// state, so a surface the learner never used for Watch Together does no work and reports nothing.
let entered = false;
export const enterSession = () => { entered = true; };
export const leaveSession = () => { entered = false; };

/**
 * Follows the Rust-owned session while the caller keeps it alive. Reads are memory-only and bounded:
 * none before the learner entered a room; the next one is scheduled only after the previous answer,
 * only while a session exists (or the runtime was busy), and never after the returned stop (screen
 * unfocused or unmounted). An answer without a session ends the following.
 */
export function followSessionState(read: () => Promise<WatchTogetherSession | null>, handlers: {
  readonly state: (next: WatchTogetherSession | null) => void;
  readonly failed: (cause: unknown) => void;
}): () => void {
  if (!entered) return () => undefined;
  let live = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const next = async () => {
    try {
      const session = await read();
      if (!live) return;
      if (!session) leaveSession();
      handlers.state(session);
      if (session) timer = setTimeout(next, SESSION_READ_MS);
    } catch (cause) {
      if (!live) return;
      if (cause instanceof RuntimeError && cause.code === 'busy') timer = setTimeout(next, SESSION_READ_MS);
      else handlers.failed(cause);
    }
  };
  void next();
  return () => { live = false; clearTimeout(timer); };
}
