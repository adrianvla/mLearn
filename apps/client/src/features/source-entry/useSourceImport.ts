import { useCallback, useRef, useState } from 'react';
import { useFocusEffect, useRouter } from 'expo-router';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text, type Phrase } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { useRuntime, type ExternalCaptureKind } from '../../bootstrap/RuntimeProvider';
import { failure, type Failure } from '../failure';

type ImportKind = 'video' | 'document' | 'images' | 'folder' | 'cards' | 'dropped' | ExternalCaptureKind;

/**
 * Every way in for a file, chosen or dropped: what it is, where it opens, and who lets go of it.
 * `onStaged` keeps cards on the screen that asks; otherwise they get a screen of their own.
 */
export function useSourceImport(packageId: string, { onStaged }: { readonly onStaged?: (source: string) => void } = {}) {
  const host = useRuntime();
  const read = useTexts();
  const router = useRouter();
  const busyRef = useRef(false);
  const intent = useRef<object | null>(null);
  const session = useRef<ReturnType<RuntimeClient['beginSourceSession']> | null>(null);
  const selection = useRef<AbortController | null>(null);
  const [busy, setBusy] = useState(false);
  const [opening, setOpening] = useState<ImportKind | null>(null);
  const [error, setError] = useState<Failure | null>(null);
  /** What the file that is being opened is called. */
  const file = useRef<string | null>(null);
  // Dropping is offered only once the window accepts drops; screens say so in their own instruction.
  const [droppable, setDroppable] = useState(false);
  const cancel = useCallback(() => {
    intent.current = null;
    selection.current?.abort();
    void session.current?.cancel().catch((cause: unknown) => {
      setError(failure(cause, text('source.openingNotStopped')));
    });
  }, []);
  // What went wrong with a file is over once the learner goes on with something else.
  useFocusEffect(useCallback(() => () => { cancel(); setError(null); }, [cancel, host, packageId]));

  async function run(kind: ImportKind, operation: (current: () => boolean) => Promise<void>) {
    if (!host.available || busyRef.current) return;
    busyRef.current = true;
    const ownedIntent = {};
    const ownedSession = host.client.beginSourceSession();
    intent.current = ownedIntent;
    session.current = ownedSession;
    const current = () => intent.current === ownedIntent && ownedSession.isCurrent();
    setBusy(true);
    setOpening(kind);
    setError(null);
    file.current = null;
    try {
      await ownedSession.ready;
      if (current()) await operation(current);
    } catch (cause: unknown) {
      if (current()) setError(aboutFile(failure(cause, text('source.notOpened'))));
    } finally {
      if (intent.current === ownedIntent) intent.current = null;
      if (session.current === ownedSession) session.current = null;
      busyRef.current = false;
      setBusy(false);
      setOpening(null);
    }
  }

  const aboutFile = (problem: Failure): Failure => file.current === null ? problem
    : { ...problem, message: text('source.aboutFile', { file: file.current, problem: problem.message }) };
  const refuse = (message: Phrase) => setError(aboutFile({ message, detail: null }));
  /** Opens files wherever they belong. Whatever they are is said by Rust, for every way in alike. */
  async function open(paths: string[], current: () => boolean, title: string | null = null) {
    if (!host.available) return;
    const { client } = host;
    file.current = title ?? (paths.length === 1 ? paths[0].split(/[\\/]/).at(-1) ?? null : null);
    const kind = await client.whatIs(paths);
    if (!current()) return;
    const [path] = paths;
    const needsLanguage = () => { if (!packageId) setError({ message: text('source.needsLanguage'), detail: null }); return !packageId; };
    switch (kind) {
      case 'video': {
        if (needsLanguage()) return;
        const opened = await client.openSource(path, packageId);
        if (current()) router.push({ pathname: '/watch', params: { id: opened.source.id } });
        return;
      }
      case 'document': {
        if (needsLanguage()) return;
        const opened = await client.openDocument(path, packageId);
        if (current()) router.push({ pathname: '/reader', params: { id: opened.source.id } });
        return;
      }
      case 'images': {
        if (needsLanguage()) return;
        const opened = await client.importImages(paths, title ?? read(text('source.imageCollection')), packageId);
        if (current()) router.push({ pathname: '/reader', params: { id: opened.source.id } });
        return;
      }
      case 'cards': case 'archive': {
        const { source } = await client.inspectExchange(path);
        if (!current()) { await client.releaseExchange(source); return; }
        if (onStaged) onStaged(source);
        else router.push({ pathname: '/cards', params: { source } });
        return;
      }
      case 'subtitles': return refuse(text('source.subtitlesAlone'));
      case 'backup': return refuse(text('source.isBackup'));
      case 'several': return refuse(text('source.dropOne'));
      case 'unknown': return refuse(text('source.unknownFile'));
    }
  }

  async function openPicked(kind: ImportKind, pick: () => Promise<string | null>, release: (path: string) => Promise<void>) {
    await run(kind, async current => {
      const path = await pick();
      if (!path) return;
      try { if (current()) await open([path], current); } finally { await release(path); }
    });
  }
  const openVideo = () => host.available ? openPicked('video', () => host.media.pick(false), host.media.releasePicked) : Promise.resolve();
  const openDocument = () => host.available ? openPicked('document', () => host.documents.pick(), host.documents.releasePicked) : Promise.resolve();
  async function openCards() {
    const exchange = host.available ? host.exchange : undefined;
    if (!exchange) return;
    await run('cards', async current => {
      const picked = await exchange.pickSource();
      if (!picked) return;
      try { if (current()) await open([picked.path], current); } finally { await picked.release(); }
    });
  }

  async function openImages(folder: boolean) {
    if (!host.available) return;
    await run(folder ? 'folder' : 'images', async current => {
      const controller = new AbortController();
      selection.current = controller;
      try {
        const picked = await host.documents.pickImages(folder, controller.signal);
        if (!picked) return;
        try { if (!controller.signal.aborted) await open(picked.paths, () => current() && !controller.signal.aborted, picked.title); } finally { await picked.release(); }
      } finally {
        if (selection.current === controller) selection.current = null;
      }
    });
  }

  async function openExternal(kind: ExternalCaptureKind) {
    const external = host.available ? host.externalCapture : undefined;
    if (!external) return;
    if (!packageId) { refuse(text('source.needsLanguage')); return; }
    await run(kind, async current => {
      const outcome = await external.capture(kind, packageId, read(kind === 'screen' ? text('source.screenRegion') : text('source.copiedText')));
      if (!current()) return;
      if (outcome.state === 'captured') {
        router.push({ pathname: '/reader', params: { id: outcome.sourceId } });
        return;
      }
      const messages = {
        permission_denied: text('source.needsPermission'),
        cancelled: text('source.nothingCaptured'),
        empty: text('source.nothingCopied'),
        too_large: kind === 'screen' ? text('source.regionTooLarge') : text('source.copiedTooLong'),
        busy: text('failure.busy'),
        unavailable: kind === 'screen' ? text('source.noScreenCapture') : text('source.noCopiedText'),
        failed: text('source.notOpened'),
      };
      setError({ message: messages[outcome.state], detail: null });
    });
  }

  useFocusEffect(useCallback(() => {
    if (!host.available || !host.media.subscribeDrop) return;
    let active = true;
    let stop: (() => void) | undefined;
    host.media.subscribeDrop(paths => {
      if (!active) return;
      void run('dropped', current => open(paths, current));
    }).then(unsubscribe => {
      if (active) { stop = unsubscribe; setDroppable(true); }
      else unsubscribe();
    }).catch(() => {
      if (active) setDroppable(false);
    });
    return () => { active = false; stop?.(); setDroppable(false); };
  }, [host, packageId]));

  return { busy, opening, error, droppable, openVideo, openDocument, openImages, openCards, openExternal, cancel };
}
