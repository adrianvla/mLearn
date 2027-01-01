import { useEffect, useRef, useState } from 'react';
import type { ReviewCommand } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { text } from '@mlearn/texts';
import type { CaptureCandidate } from './CaptureList';
import { prepareSourcePractice } from './sourcePractice';
import { failure, type Failure } from '../failure';

/** A view owns cancellation; an uncertain native admission retains its intent. */
export function useSourcePractice(client: RuntimeClient, candidates: readonly CaptureCandidate[],
  scope: string, onStarted: (sessionId: string) => void) {
  const identity = JSON.stringify([scope, candidates.map(({ key, content }) => [key, content.packageRevision,
    content.source?.sourceId, content.source?.contentRevision, content.source?.locator])]);
  const current = useRef(identity); current.current = identity;
  const owner = useRef<object | null>(null);
  const operation = useRef<AbortController | null>(null);
  // True while a started operation is still preparing, before its admission is sent.
  const preparing = useRef(false);
  // A learner's request whose preparation a change of words interrupted.
  const requested = useRef(false);
  const command = useRef<ReviewCommand | null>(null);
  const commandContext = useRef({ client, scope, identity });
  const [pending, setPending] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  const [retry, setRetry] = useState(false);
  useEffect(() => {
    const next = {}; owner.current = next;
    // Hiding an empty projection cancels its preparation, not a prepared
    // admission's receipt. A different source/client or selection retires it.
    if (commandContext.current.client !== client || commandContext.current.scope !== scope
      || candidates.length > 0 && commandContext.current.identity !== identity) {
      command.current = null; commandContext.current = { client, scope, identity };
    }
    setPending(false);
    if (!command.current) setError(null);
    setRetry(command.current !== null);
    // Words that arrive while Practice prepares (a later passage's analysis) restart the
    // request with the current view instead of dropping it; hiding the words cancels it.
    if (requested.current) {
      requested.current = false;
      if (candidates.length > 0 && !command.current) void restart.current();
    }
    return () => {
      if (owner.current === next) {
        requested.current = operation.current !== null && preparing.current;
        owner.current = null; operation.current?.abort(); operation.current = null;
      }
    };
  }, [client, identity, scope, candidates.length]);
  async function start() {
    if (operation.current) return;
    const controller = new AbortController();
    operation.current = controller;
    const capturedOwner = owner.current;
    const active = () => capturedOwner !== null && owner.current === capturedOwner && current.current === identity;
    setPending(true); setError(null);
    preparing.current = true;
    try {
      const prepared = command.current ?? await prepareSourcePractice(client, candidates, controller.signal);
      if (!active()) return;
      preparing.current = false;
      if (!command.current) commandContext.current = { client, scope, identity };
      command.current = prepared;
      const { session } = await client.review(prepared);
      if (!active()) return;
      command.current = null; setRetry(false);
      onStarted(session.id);
    } catch (cause) {
      if (active()) {
        setError(failure(cause, text('practice.didNotStart')));
        setRetry(command.current !== null);
      }
    } finally {
      if (operation.current === controller) { operation.current = null; preparing.current = false; }
      if (active()) setPending(false);
    }
  }
  const restart = useRef(start); restart.current = start;
  return { pending, error, retry, start };
}
