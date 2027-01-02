import { RuntimeError } from './errors';

/** Places for so many at once. Whoever finds none free waits for one in turn, and is told after a while that none came. */
export function places(count: number, patienceMs: number) {
  let taken = 0;
  const waiting: (() => void)[] = [];
  return {
    /** Nothing to wait for: the place is taken already. */
    take(signal: AbortSignal | undefined): Promise<void> | null {
      if (taken < count) { taken++; return null; }
      return new Promise((resolve, reject) => {
        const leave = (cause: RuntimeError) => () => {
          const at = waiting.indexOf(next);
          if (at < 0) return;
          waiting.splice(at, 1); finish(); reject(cause);
        };
        const stopped = leave(new RuntimeError('cancelled', 'Nobody waits for this any more.'));
        const timer = setTimeout(leave(new RuntimeError('busy')), patienceMs);
        const finish = () => { clearTimeout(timer); signal?.removeEventListener('abort', stopped); };
        const next = () => { finish(); resolve(); };
        waiting.push(next);
        signal?.addEventListener('abort', stopped, { once: true });
      });
    },
    /** The next one in turn takes the place over. */
    give() { const next = waiting.shift(); if (next) next(); else taken--; },
  };
}
