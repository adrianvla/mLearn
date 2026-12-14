import type { WatchTogetherSession } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';

export const SESSION_READ_MS = 250;

/**
 * Follows the Rust-owned session while the caller keeps it alive. Reads are memory-only and bounded:
 * the next one is scheduled only after the previous answer, only while a session exists (or the
 * runtime was busy), and never after the returned stop (screen unfocused or unmounted).
 */
export function followSessionState(read: () => Promise<WatchTogetherSession | null>, handlers: {
  readonly state: (next: WatchTogetherSession | null) => void;
  readonly failed: (cause: unknown) => void;
}): () => void {
  let live = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const next = async () => {
    try {
      const session = await read();
      if (!live) return;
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
