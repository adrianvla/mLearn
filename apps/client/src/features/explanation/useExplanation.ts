import { useEffect, useRef, useState } from 'react';
import type { ConversationGeneration, ConversationRetry, SourceAnchor } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { failure, type Failure } from '../failure';
import { explanationRequest } from './answer';

type Flight = {
  readonly admit: () => Promise<ConversationGeneration>;
  readonly sourceIdentity: string;
  admission: Promise<ConversationGeneration> | null;
  cancellation: Promise<void> | null;
  cancelled: boolean;
  generation: ConversationGeneration | null;
  stop: ReturnType<RuntimeClient['prepareConversationStop']> | null;
  wake: (() => void) | null;
};
const running = (generation: ConversationGeneration | null) =>
  generation?.status === 'pending' || generation?.status === 'streaming';

export type Explanation = ReturnType<typeof useExplanation>;

/** One source's explanation while its panel's owner is on screen; the shared native generation owner owns the job. */
export function useExplanation({ client, source, onOpen }: {
  readonly client: RuntimeClient;
  readonly source: SourceAnchor | null;
  /** The panel is about to show: what it replaces goes away. */
  readonly onOpen?: () => void;
}) {
  const [open, setOpen] = useState(false);
  const shown = useRef(false);
  const instruction = useRef(explanationRequest);
  const [generation, setGeneration] = useState<ConversationGeneration | null>(null);
  const [answer, setAnswer] = useState('');
  const [pending, setPending] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState<Failure | null>(null);
  // A failure the panel has shown is not said a second time beside the action once the panel is closed.
  const [read, setRead] = useState(false);
  // Explain needs a text provider; without one it says so beside the action instead of opening a doomed panel.
  const [providerMissing, setProviderMissing] = useState(false);
  const [providerEndpoint, setProviderEndpoint] = useState<string | null>(null);
  const mounted = useRef(true);
  const active = useRef<Flight | null>(null);
  const displayed = useRef<Flight | null>(null);
  const uncertain = useRef<Flight | null>(null);
  const intentEpoch = useRef(0);
  const sourceIdentity = JSON.stringify(source);
  const currentSource = useRef(sourceIdentity);
  currentSource.current = sourceIdentity;

  function setShown(value: boolean) {
    shown.current = value;
    setOpen(value);
    if (value) setRead(true);
  }
  function fail(problem: Failure) {
    setError(problem);
    setRead(shown.current);
  }
  function report(cause: unknown, message = 'This explanation didn’t finish.') {
    if (mounted.current) fail(failure(cause, message));
    else console.error(`Explanation cleanup failed; what was written stays stored: ${cause instanceof Error ? cause.message : String(cause)}`);
  }
  const stopFailed = (cause: unknown) => report(cause, 'The explanation couldn’t be stopped.');
  function resolveAdmission(flight: Flight): Promise<ConversationGeneration> {
    if (flight.generation) return Promise.resolve(flight.generation);
    flight.admission ??= flight.admit().then(value => {
      flight.generation = value;
      return value;
    }).finally(() => { flight.admission = null; });
    return flight.admission;
  }
  function cancel(flight: Flight): Promise<void> {
    flight.cancelled = true;
    flight.wake?.();
    if (flight.cancellation) return flight.cancellation;
    if (displayed.current === flight) setStopping(true);
    uncertain.current ??= flight;
    const inFlight = flight.admission !== null;
    const stop = async () => {
      let admitted: ConversationGeneration;
      try { admitted = await resolveAdmission(flight); }
      catch (cause) {
        if (!inFlight) throw cause;
        // Closing may precede a lost admission/validation receipt. Recover
        // exactly that command through Rust's receipt, never a fresh request.
        admitted = await resolveAdmission(flight);
      }
      if (running(admitted)) {
        flight.stop ??= client.prepareConversationStop(admitted.id);
        admitted = await client.stopConversationGeneration(flight.stop);
      }
      flight.generation = admitted;
      if (uncertain.current === flight) uncertain.current = null;
      if (mounted.current && displayed.current === flight) {
        setGeneration(admitted);
        // A stop that lands on a cancelled generation supersedes an earlier lost-receipt failure.
        if (admitted.status === 'cancelled') setError(null);
      }
    };
    flight.cancellation = stop().catch(cause => {
      flight.cancellation = null;
      throw cause;
    }).finally(() => { if (mounted.current && displayed.current === flight) setStopping(false); });
    return flight.cancellation;
  }
  useEffect(() => {
    mounted.current = true;
    return () => {
      mounted.current = false;
      intentEpoch.current++;
      const flight = active.current ?? displayed.current ?? uncertain.current;
      if (flight) void cancel(flight).catch(stopFailed);
    };
  }, [client]);
  useEffect(() => {
    intentEpoch.current++;
    const flight = active.current ?? displayed.current ?? uncertain.current;
    active.current = null;
    displayed.current = null;
    if (flight) void cancel(flight).catch(stopFailed);
    setPending(false);
    setStopping(false);
    setShown(false);
    setGeneration(null);
    setAnswer('');
    setError(null);
    setProviderMissing(false);
  }, [sourceIdentity]);

  async function observe(flight: Flight, admitted: ConversationGeneration) {
    flight.generation = admitted;
    if (flight.cancelled) {
      await cancel(flight);
      return;
    }
    while (!flight.cancelled) {
      const [current, page] = await Promise.all([
        client.conversationGeneration(admitted.id),
        client.conversationMessages(admitted.conversationId),
      ]);
      if (flight.cancelled || !mounted.current || active.current !== flight) return;
      const message = page.items.find(item => item.id === admitted.assistantMessageId);
      if (!message) throw new Error('The saved explanation response is unavailable.');
      flight.generation = current;
      setGeneration(current);
      setAnswer(message.text);
      if (!running(current)) {
        if (current.status !== 'complete' && current.status !== 'cancelled')
          fail({ message: 'This explanation didn’t finish.', detail: current.error ?? null });
        return;
      }
      // This is bounded progress sampling across the common native command
      // transport, not a retry of generation or a token-by-token IPC stream.
      await new Promise<void>(resolve => {
        const timer = setTimeout(() => { flight.wake = null; resolve(); }, 350);
        flight.wake = () => { clearTimeout(timer); flight.wake = null; resolve(); };
      });
    }
  }
  async function begin(admit: () => Promise<ConversationGeneration>) {
    if (active.current) return;
    const flight: Flight = { admit, sourceIdentity, admission: null, cancellation: null,
      cancelled: false, generation: null, stop: null, wake: null };
    active.current = flight;
    displayed.current = flight;
    setPending(true);
    setError(null);
    uncertain.current = flight;
    try {
      const admitted = await resolveAdmission(flight);
      if (!flight.cancelled && uncertain.current === flight) uncertain.current = null;
      await observe(flight, admitted);
    } catch (cause) {
      if (mounted.current && !flight.cancelled && active.current === flight) report(cause);
    } finally {
      if (active.current === flight) {
        active.current = null;
        if (mounted.current) setPending(false);
      }
    }
  }
  async function request() {
    if (active.current || !source) return;
    const owned = ++intentEpoch.current;
    if (uncertain.current) {
      setPending(true);
      try { await cancel(uncertain.current); }
      catch (cause) {
        if (mounted.current && currentSource.current === sourceIdentity && intentEpoch.current === owned) {
          setPending(false);
          stopFailed(cause);
        }
        return;
      }
    }
    if (!mounted.current || currentSource.current !== sourceIdentity || intentEpoch.current !== owned) return;
    const command = client.prepareConversationExplanation(source, instruction.current);
    setGeneration(null);
    setAnswer('');
    void begin(() => client.explainConversationSource(command));
  }
  /** Continues what was lost, stopped or failed; a finished explanation is asked for again. */
  function retry() {
    if (uncertain.current) {
      const flight = uncertain.current;
      if (flight.cancelled) { setError(null); void cancel(flight).catch(stopFailed); }
      else void begin(flight.admit);
    } else if (generation && running(generation)) {
      void begin(() => Promise.resolve(generation));
    } else if (generation && generation.status !== 'complete') {
      const previous = generation;
      let prepared: ConversationRetry | null = null;
      void begin(async () => {
        if (!prepared) {
          const conversation = await client.conversation(previous.conversationId);
          prepared = client.prepareConversationRetry(previous, conversation);
        }
        return client.retryConversationGeneration(prepared, previous);
      });
    } else {
      void request();
    }
  }
  async function show() {
    // The runtime refuses a provider without an endpoint and model, so that case never opens the panel.
    let missing = false;
    try {
      const provider = await client.conversationProvider();
      missing = !provider.endpoint.trim() || !provider.model.trim();
      if (mounted.current) setProviderEndpoint(provider.endpoint);
    } catch { /* Unreadable settings: the panel reports the real failure. */ }
    if (!mounted.current || currentSource.current !== sourceIdentity) return;
    setProviderMissing(missing);
    if (missing) return;
    onOpen?.();
    setShown(true);
    // The settings were read before this, and the explanation may have stopped meanwhile.
    if (generation || displayed.current?.generation || active.current) return;
    const flight = uncertain.current;
    if (flight?.sourceIdentity !== sourceIdentity) void request();
    else if (flight.cancelled) {
      displayed.current = flight;
      void cancel(flight).catch(stopFailed);
    } else void begin(flight.admit);
  }
  function stop() {
    intentEpoch.current++;
    setPending(false);
    const flight = active.current ?? displayed.current ?? uncertain.current;
    if (flight) void cancel(flight).catch(stopFailed);
  }
  const state = stopping ? 'stopping' as const : pending ? 'writing' as const : error ? 'failed' as const
    : generation?.status === 'cancelled' ? 'stopped' as const : generation?.status === 'complete' ? 'complete' as const : 'writing' as const;
  return { source, open, isOpen: () => shown.current, state, answer, error, missed: read ? null : error, providerMissing, providerEndpoint,
    show, stop, retry,
    close() { setShown(false); stop(); },
    ask(question: string) { instruction.current = question; void request(); },
    dismissProvider() { setProviderMissing(false); } };
}
