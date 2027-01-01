import { useEffect, useRef, useState } from 'react';
import type { ExchangeTally, ImportedSets } from '@mlearn/contracts';
import { follow, type RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase, type Said } from '@mlearn/texts';
import type { Failure } from '../failure';
import { languageOption, type LanguageOption } from '../linguistic';
import { canRetry, exchangeFailure } from './copy';
import { unnamedLanguage } from './packageOptions';

type Unsaved = { readonly at: 'save'; readonly failure: Failure; readonly place: string; readonly retry: (() => void) | null };
type Stopped = { readonly at: 'load' | 'import'; readonly failure: Failure; readonly canRetry: boolean };
type Progress = { readonly processed: number; readonly total: number; readonly next: number | null; readonly tally: ExchangeTally };

/**
 * How imported cards are read: those of a staged source, which can be taken in, or without one those that are
 * already here, where a change works them out anew.
 */
export function useImportedSets({ client, source, packages, unread, onImported }: {
  readonly client: RuntimeClient;
  readonly source: string | null;
  readonly packages: readonly LanguageOption<Said>[];
  /** What to say if they could not be read. */
  readonly unread: Phrase;
  readonly onImported?: () => void;
}) {
  const [value, setValue] = useState<ImportedSets | null>(null);
  const [reading, setReading] = useState<{ readonly read: number; readonly total: number } | null>(null);
  const [installable, setInstallable] = useState<readonly LanguageOption<Said>[]>([]);
  const [busy, setBusy] = useState<'load' | 'save' | 'import' | null>('load');
  const [error, setError] = useState<Stopped | Unsaved | null>(null);
  const [progress, setProgress] = useState<Progress | null>(null);
  const alive = useRef(true);

  async function load(signal?: AbortSignal) {
    setBusy('load'); setError(null);
    try {
      const found = await client.importedSets(source, signal, (read, total) => { if (alive.current && !signal?.aborted) setReading({ read, total }); });
      if (alive.current && !signal?.aborted) setValue(found);
    } catch (cause) {
      if (alive.current && !signal?.aborted) setError({ at: 'load', failure: exchangeFailure(cause, unread), canRetry: canRetry(cause) });
    } finally { if (alive.current && !signal?.aborted) setBusy(null); }
  }
  // What the installed languages can read decides what is recognized, so another set of them is asked again.
  const readable = packages.map(option => option.value).sort().join(' ');
  useEffect(() => {
    const left = new AbortController();
    alive.current = true;
    void load(left.signal);
    return () => { alive.current = false; left.abort(); };
  }, [client, source, readable]);
  useEffect(() => {
    const left = new AbortController();
    client.availablePackages(left.signal).then(found => {
      if (!left.signal.aborted) setInstallable(found.map(plugin => languageOption(plugin, unnamedLanguage)));
    }, () => { /* Without a catalog only installed languages and a typed name are offered. */ });
    return () => left.abort();
  }, [client]);
  // What is left is worked out in the background.
  const hasLeft = !!value?.left;
  useEffect(() => {
    if (!hasLeft || busy) return;
    const gone = new AbortController();
    void follow(client, 'anki_notes', () => client.importedSets(source, gone.signal), {
      signal: gone.signal,
      told: found => { setValue(found); return found.left ? undefined : 'done'; },
      failed: cause => setError({ at: 'load', failure: exchangeFailure(cause, unread), canRetry: canRetry(cause) }),
      recovered: () => setError(null),
    });
    return () => gone.abort();
  }, [client, source, hasLeft, busy]);

  async function save(place: string, change: () => Promise<ImportedSets>) {
    if (busy) return;
    setBusy('save'); setError(null);
    try {
      const found = await change();
      if (alive.current) { setValue(found); setProgress(null); }
    } catch (cause) {
      if (alive.current) setError({ at: 'save', place, failure: exchangeFailure(cause, text('settings.changeNotSaved')),
        retry: canRetry(cause) ? () => void save(place, change) : null });
    } finally { if (alive.current) setBusy(null); }
  }

  async function take() {
    if (busy || source === null) return;
    setBusy('import'); setError(null);
    const resumed = progress?.next ?? null;
    let offset: number | null = resumed ?? 0;
    let tally: ExchangeTally = resumed !== null && progress ? progress.tally : { created: 0, reused: 0, updated: 0, reviews: 0, issues: [] };
    try {
      while (offset !== null) {
        const step = await client.importRows(source, offset);
        tally = { created: tally.created + step.tally.created, reused: tally.reused + step.tally.reused,
          updated: tally.updated + step.tally.updated, reviews: tally.reviews + step.tally.reviews,
          issues: [...tally.issues, ...step.tally.issues].slice(0, 200) };
        offset = step.next;
        if (!alive.current) return;
        setProgress({ processed: step.processed, total: step.total, next: step.next, tally });
      }
      onImported?.();
    } catch (cause) {
      if (alive.current) setError({ at: 'import', failure: exchangeFailure(cause, text('cards.stopped')), canRetry: canRetry(cause) });
    } finally { if (alive.current) setBusy(null); }
  }

  const unsaved = (place: string) => error?.at === 'save' && error.place === place ? error : null;
  return { client, source, value, reading, installable, busy, error, progress, load, save, take, unsaved };
}
export type ImportedCards = ReturnType<typeof useImportedSets>;
