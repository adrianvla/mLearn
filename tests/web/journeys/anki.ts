/// <reference types="node" />
import { createServer, type Server } from 'node:http';

/** A local AnkiConnect stand-in: one deck with a mapped note, a note type without the phrase field, and review history. */
export async function fakeAnki() {
  const added: Record<string, unknown>[] = [];
  const notes = [
    { noteId: 1700000000101, modelName: 'Basic', tags: ['anki'], mod: 1700000500, cards: [17001],
      fields: { Front: { value: 'shore', order: 0 }, Back: { value: 'the land along a river', order: 1 } } },
    { noteId: 1700000000102, modelName: 'Cloze', tags: [], mod: 1700000500, cards: [17002],
      fields: { Text: { value: 'The {{c1::river}} is wide.', order: 0 } } },
  ];
  const reviews: Record<number, unknown[]> = { 17001: [{ id: 1700000100000, ease: 3, ivl: 4, time: 5200, type: 1 }] };
  const results: Record<string, (params: any) => unknown> = {
    version: () => 6, deckNames: () => ['Default', 'Vocabulary'], modelNames: () => ['Basic', 'Cloze'],
    findNotes: () => notes.map(note => note.noteId),
    notesInfo: params => notes.filter(note => params.notes.includes(note.noteId)),
    getReviewsOfCards: () => reviews,
    retrieveMediaFile: () => false,
    addNote: params => { added.push(params.note.fields); return 1800000000000 + added.length; },
  };
  const server: Server = createServer(async (request, response) => {
    const chunks: Buffer[] = [];
    for await (const chunk of request) chunks.push(chunk as Buffer);
    const body = JSON.parse(Buffer.concat(chunks).toString());
    const answer = results[body.action];
    response.writeHead(200, { 'Content-Type': 'application/json' });
    response.end(JSON.stringify(answer ? { result: answer(body.params), error: null } : { result: null, error: 'unsupported action' }));
  });
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve));
  const address = server.address();
  if (!address || typeof address === 'string') throw new Error('Fake AnkiConnect did not bind');
  /** The learner answers the card that was sent last, over there, and it comes again after `days`. */
  const answerSent = (days: number) => {
    const { Front, Back } = added.at(-1) as { Front: string; Back: string };
    notes.push({ noteId: 1800000000000 + added.length, modelName: 'Basic', tags: [], mod: 1800000500, cards: [18000 + added.length],
      fields: { Front: { value: Front, order: 0 }, Back: { value: Back, order: 1 } } });
    reviews[18000 + added.length] = [{ id: 1700000300000, ease: 3, ivl: days, time: 4100, type: 1 }];
  };
  return { url: `http://127.0.0.1:${address.port}`, added, answerSent,
    close: () => new Promise<void>(resolve => { server.closeAllConnections(); server.close(() => resolve()); }) };
}
