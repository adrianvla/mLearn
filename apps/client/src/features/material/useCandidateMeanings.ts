import { useEffect, useRef, useState } from 'react';
import type { Candidate, DictionaryResult } from '@mlearn/contracts';
import { RuntimeError } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import { failure, type Failure } from '../failure';
import type { CaptureCandidate } from './CaptureList';

/** A candidate that stands in a text, with the word as the text gave it: its form there decides the meaning. */
export type TextCandidate = CaptureCandidate & { readonly word: Candidate };

/** Looks up at most six words; each source supplies its own scoped native read. */
export type MeaningLookup = (words: Candidate[]) => Promise<readonly DictionaryResult[]>;

/** How long a read waits before it asks again, each time the runtime is still busy with something else. */
const waits = [200, 400, 800, 1600, 2000];
async function whenFree<T>(read: () => Promise<T>, signal: AbortSignal): Promise<T> {
  for (const wait of waits) {
    try { return await read(); } catch (cause) {
      if (!(cause instanceof RuntimeError && cause.code === 'busy')) throw cause;
      await new Promise<void>(resolve => {
        const timer = setTimeout(resolve, wait);
        signal.addEventListener('abort', () => { clearTimeout(timer); resolve(); }, { once: true });
      });
      if (signal.aborted) throw cause;
    }
  }
  return read();
}

/**
 * Nearby meanings for a view's capture candidates, read in bounded batches. A changed scope replaces
 * the previous result rather than mixing entries from another view; within one scope the last entries
 * stay shown while a grown candidate set waits for its read. A null lookup defers reading (the owner
 * is still analysing with the same native guest) without discarding what was loaded. A runtime that is
 * busy all the same is asked again a few times before that is a failure.
 */
export function useCandidateMeanings(lookup: MeaningLookup | null, scope: string, candidates: readonly TextCandidate[]) {
  const identity = JSON.stringify([scope, candidates.map(candidate => candidate.word)]);
  const [loaded, setLoaded] = useState<{ scope: string; identity: string; items: readonly DictionaryResult[] } | null>(null);
  // The identity/reload pair already read, so re-enabling a deferred lookup does not read it again.
  const read = useRef<string | null>(null);
  const [error, setError] = useState<{ identity: string; failure: Failure } | null>(null);
  const [reload, setReload] = useState(0);
  const current = useRef({ lookup, candidates });
  current.current = { lookup, candidates };
  const enabled = lookup !== null;
  useEffect(() => {
    const { lookup: load, candidates: selected } = current.current;
    const attempt = JSON.stringify([identity, reload]);
    if (!load || read.current === attempt) return;
    const controller = new AbortController();
    const { signal } = controller;
    setError(null);
    void (async () => {
      const items: DictionaryResult[] = [];
      const words = selected.map(candidate => candidate.word);
      for (let offset = 0; offset < words.length; offset += 6) {
        const batch = await whenFree(() => load(words.slice(offset, offset + 6)), signal);
        if (signal.aborted) return;
        items.push(...batch);
      }
      if (!signal.aborted) { read.current = attempt; setLoaded({ scope, identity, items }); }
    })().catch((cause: unknown) => {
      if (!signal.aborted) setError({ identity, failure: failure(cause, text('reader.entriesLost')) });
    });
    return () => controller.abort();
  }, [identity, enabled, reload]);
  const items = loaded?.scope === scope ? loaded.items : [];
  const failed = error?.identity === identity ? error.failure : null;
  return {
    items,
    error: failed,
    pending: enabled && !failed && loaded?.identity !== identity,
    retry: () => { setError(null); setReload(value => value + 1); },
    resolve(candidate: CaptureCandidate): CaptureCandidate | null {
      const entry = items.find(item => item.state === 'available' && item.summary.targetId === candidate.key);
      if (entry?.state !== 'available') return null;
      const { title, presentation, reading, summary } = entry.summary;
      return { ...candidate, content: { ...candidate.content, sound: reading ?? '', meaning: summary },
        ...(title && title !== candidate.content.phrase ? { headword: { text: title, presentation } } : {}) };
    },
  };
}
