import type { KnownItem, MetItem } from '@mlearn/contracts';
import { createRuntimeClient, RuntimeError, type Transport } from '../src/client.ts';

export const metItem: MetItem = { packageId: 'package', expectedRevision: null, item: 'target', seen: [] };
export const knownItem: KnownItem = {
  packageId: 'package', packageVersion: '1', packageRevision: 'a'.repeat(64),
  item: { item: 'target', label: 'Word', shown: [{ ch: 'text', v: 'word' }],
    links: [{ link: 'target', kind: 'meaning', ends: { meaning: { dot: 'sense', shown: [{ ch: 'text', v: 'gloss' }] } } }],
    main: { 'package:meaning': 'target>meaning' }, attribution: 'Fixture' },
  sounds: { shown: null, reading: null, spoken: 'word' },
  states: [{ link: 'target>meaning', state: 'known' }],
  said: [],
  meant: [],
};

/** In-memory ticket owner for wire fixtures; ordinary and bounded lanes stay independent. */
export function createBoundedReadTestClient(transport: Transport, patienceMs?: number) {
  let sequence = 0;
  const tickets = new Map<string, { completion: Promise<void> | null }>();
  return createRuntimeClient({
    ...transport,
    boundedReads: {
      async begin() {
        const id = `fixture-${++sequence}`;
        tickets.set(id, { completion: null });
        return id;
      },
      async execute(id, raw) {
        const ticket = tickets.get(id);
        if (!ticket || ticket.completion) throw new RuntimeError('cancelled', 'Ticket is not available.');
        const execution = transport.execute(raw);
        ticket.completion = execution.then(() => {}, () => {});
        try { return await execution; }
        finally { tickets.delete(id); }
      },
      async cancel(id) {
        const ticket = tickets.get(id);
        tickets.delete(id);
        await ticket?.completion;
      },
    },
  }, patienceMs);
}
