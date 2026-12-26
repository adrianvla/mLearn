import { useCallback, useState } from 'react';
import { useFocusEffect } from 'expo-router';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { failure, type Failure } from '../failure';

/** What a read says before everything is worked out, and whether it is final. */
export interface LearnerAnswer<T> { readonly value: T | null; readonly ready: boolean }

/** Reads what mLearn believes about the learner while the screen is open, and again once that is worked out. `read` has
 * to keep its identity as long as it asks the same. */
export function useLearnerRead<T>(client: RuntimeClient, read: (signal: AbortSignal) => Promise<LearnerAnswer<T>>, message: string) {
  const [answer, setAnswer] = useState<LearnerAnswer<T> | null>(null);
  const [problem, setProblem] = useState<Failure | null>(null);
  const [attempt, setAttempt] = useState(0);
  useFocusEffect(useCallback(() => {
    const controller = new AbortController();
    const { signal } = controller;
    setAnswer(null);
    setProblem(null);
    void (async () => {
      try {
        let next = await read(signal);
        if (!signal.aborted) setAnswer(next);
        while (!next.ready && !signal.aborted) {
          await client.learnerReady(signal);
          next = await read(signal);
          if (!signal.aborted) setAnswer(next);
        }
      } catch (cause) {
        if (!signal.aborted) setProblem(failure(cause, message));
      }
    })();
    return () => controller.abort();
  }, [client, read, message, attempt]));
  return { value: answer?.value ?? null, gettingReady: !problem && !answer?.ready, problem,
    retry: () => setAttempt(value => value + 1) };
}
