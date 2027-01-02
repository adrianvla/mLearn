import { useCallback, useEffect, useRef } from 'react';
import { AppState } from 'react-native';
import type { ReviewEncounter, ReviewEncounterId, Timing } from '@mlearn/contracts';

interface Watch { readonly id: ReviewEncounterId; readonly shown: number | null; readonly answered: number | null }

/** How long the open question has been on screen, and when its answer was shown. Nothing after a pause or a moment away,
 * for an earlier answer or for a question that was open before: that time is not known. */
export function useAnswerTime(encounter: ReviewEncounter | null, active: boolean) {
  const watch = useRef<Watch | null>(null);
  const id = encounter?.id ?? null;
  const answered = encounter?.conditions.revealed === true || !!encounter?.capture;
  const known = active && encounter?.correction === false;
  useEffect(() => {
    const now = performance.now();
    const running = watch.current?.id === id ? watch.current : null;
    if (id === null) watch.current = null;
    else if (!known) watch.current = { id, shown: null, answered: null };
    else if (!running) watch.current = { id, shown: answered ? null : now, answered: null };
    else if (answered && running.answered === null) watch.current = { ...running, answered: now };
  }, [id, answered, known]);
  useEffect(() => {
    const away = AppState.addEventListener('change', state => {
      if (state !== 'active' && watch.current) watch.current = { ...watch.current, shown: null };
    });
    return () => away.remove();
  }, []);
  return useCallback((of: ReviewEncounterId): Timing | null => {
    const { id: open, shown, answered: at } = watch.current ?? {};
    if (open !== of || shown == null || at == null) return null;
    const submitted = Math.round(performance.now() - shown);
    return submitted < 2 ** 32 ? { answered: Math.round(at - shown), submitted } : null;
  }, []);
}
