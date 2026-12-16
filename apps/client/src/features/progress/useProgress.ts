import { useCallback, useEffect, useRef, useState } from 'react';
import type { CollectionQuery, HistoryEntry, ProgressPage } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { cancelled, failure, type Failure } from '../failure';

export interface Progress {
  readonly totals: Pick<ProgressPage, 'attempts' | 'assessed' | 'fluent'> | null;
  readonly items: readonly HistoryEntry[];
  readonly more: boolean;
  readonly pending: boolean;
  readonly error: Failure | null;
  readonly loadMore: () => void;
  readonly retry: () => void;
}

/**
 * Bounded scoped progress reads: one page of at most sixteen entries per request, appended on demand.
 * A scope change or unmount cancels the read in flight, so a stale page never lands.
 */
export function useProgress(client: Pick<RuntimeClient, 'progress'> | null, scope: CollectionQuery | null, enabled = true): Progress {
  const [totals, setTotals] = useState<Progress['totals']>(null);
  const [items, setItems] = useState<readonly HistoryEntry[]>([]);
  const [next, setNext] = useState<string | null>(null);
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [reload, setReload] = useState(0);
  const flight = useRef<AbortController | null>(null);
  const scopeKey = JSON.stringify(scope);

  const read = useCallback((after: string | null) => {
    if (!client) return;
    flight.current?.abort();
    const controller = new AbortController();
    flight.current = controller;
    setPending(true);
    setError(null);
    client.progress({ scope: JSON.parse(scopeKey) as CollectionQuery | null, capability: null, after }, controller.signal).then(page => {
      if (controller.signal.aborted) return;
      setTotals({ attempts: page.attempts, assessed: page.assessed, fluent: page.fluent });
      setItems(current => after === null ? page.items : [...current, ...page.items]);
      setNext(page.next);
    }).catch((cause: unknown) => {
      if (!controller.signal.aborted && !cancelled(cause)) setError(failure(cause, 'Your progress couldn’t be loaded.'));
    }).finally(() => { if (!controller.signal.aborted) setPending(false); });
  }, [client, scopeKey]);

  useEffect(() => {
    if (!enabled) return;
    setTotals(null); setItems([]); setNext(null);
    read(null);
    return () => { flight.current?.abort(); flight.current = null; };
  }, [enabled, read, reload]);

  return { totals, items, more: next !== null, pending, error,
    loadMore: () => { if (next !== null && !pending) read(next); },
    retry: () => setReload(value => value + 1) };
}
