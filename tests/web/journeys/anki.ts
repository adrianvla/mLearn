/// <reference types="node" />
import { createServer, type Server } from 'node:http';
import { expect, type Locator, type Page } from '@playwright/test';

/** A local AnkiConnect stand-in: one deck with a mapped note, a note type mLearn can't be sure about, and review history. */
export async function fakeAnki() {
  const added: Record<string, unknown>[] = [];
  const notes = [
    { noteId: 1700000000101, modelName: 'Basic', tags: ['anki'], mod: 1700000500, cards: [17001],
      fields: { Front: { value: 'shore', order: 0 }, Back: { value: 'the land along a river', order: 1 } } },
    { noteId: 1700000000102, modelName: 'Cloze', tags: [], mod: 1700000500, cards: [17002],
      fields: { Text: { value: 'The {{c1::river}} is wide.', order: 0 } } },
  ];
  const reviews: Record<number, unknown[]> = { 17001: [{ id: 1700000100000, ease: 3, ivl: 4, time: 5200, type: 1 }] };
  const decks = { Default: 1, Vocabulary: 2 };
  const kinds = { Basic: 1, Cloze: 2 };
  const results: Record<string, (params: any) => unknown> = {
    version: () => 6, deckNames: () => Object.keys(decks), modelNames: () => Object.keys(kinds),
    deckNamesAndIds: () => decks, modelNamesAndIds: () => kinds,
    modelTemplates: ({ modelName }) => modelName === 'Basic' ? { 'Card 1': { Front: '{{Front}}', Back: '{{FrontSide}}<hr id=answer>{{Back}}' } }
      : { Cloze: { Front: '{{cloze:Text}}', Back: '{{cloze:Text}}' } },
    modelFieldNames: ({ modelName }) => modelName === 'Basic' ? ['Front', 'Back'] : ['Text'],
    findCards: ({ query }) => query === 'deck:filtered' || query.includes('Default') ? [] : notes.flatMap(note => note.cards),
    cardsInfo: params => notes.flatMap(note => note.cards.filter(card => params.cards.includes(card))
      .map(card => ({ cardId: card, note: note.noteId, ord: 0, deckName: 'Vocabulary', modelName: note.modelName }))),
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

/** What the learner does with a note type that nobody can be sure about: its language, each field, and that it is right. */
export async function setUp(page: Page, list: Locator, name: string, language: string, fields: Record<string, string>) {
  const type = list.getByTestId('anki-note-type').filter({ hasText: name });
  const choose = async (label: string, value: string) => {
    const select = type.getByRole('combobox', { name: new RegExp(`^${label}\\b`) });
    if (await select.textContent() === value) return;
    await select.click();
    await page.getByRole('option', { name: value, exact: true }).click();
    await expect(select).toHaveText(value);
    await expect(select).toBeEnabled();
  };
  await choose('Language of', language);
  for (const [field, part] of Object.entries(fields)) await choose(`${field} is`, part);
  const right = type.getByRole('button', { name: /is right$/ });
  if (await right.isVisible()) await right.click();
  await expect(type.getByTestId('anki-note-type-state')).toHaveText('Ready');
}
