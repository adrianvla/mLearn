/// <reference types="node" />
import { createHash } from 'node:crypto';
import path from 'node:path';
import { DatabaseSync } from 'node:sqlite';
import type { RuntimeClient } from '@mlearn/runtime-client';
import type { ReviewSession } from '@mlearn/contracts';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { anHourLater, type NativeCore } from './journeys/fixture';
import { mainLink, named } from './words';

export const english = 'org.mlearn.english';
const DAY = 86_400_000;
/** The brain keeps how learning was at the end of every such stretch of the calendar (`CHAPTER` in crates/brain). */
const CHAPTER = 28 * DAY;

/** A card of a dictionary word, as Capture makes one. */
export async function saveCard(client: RuntimeClient, phrase: string) {
  const known = await client.lookUp(named(english, `wordnet:${phrase}`));
  const saved = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial(english), phrase, targetId: known.item.item,
    packageRevision: known.packageRevision, meaning: known.item.senses?.[0]?.definitions[0] ?? '' }));
  if (saved.status !== 'saved') throw new Error(`${phrase} was not saved`);
  return known;
}

/** Misses every question of a Review and starts a new one an hour later, until a miss asks what it was taken for. */
export async function missUntilAsked(client: RuntimeClient, native: NativeCore): Promise<ReviewSession> {
  for (let round = 0; round < 8; round += 1) {
    let { session } = await client.review(client.prepareReviewStart({ kind: 'continuous' }));
    while (session.encounter) {
      const { id, targets } = session.encounter;
      session = (await client.review(client.prepareReviewMutation(session, { kind: 'reveal', encounterId: id }))).session;
      session = (await client.review(client.prepareReviewMutation(session, { kind: 'submit', response: { encounterId: id,
        grades: targets.map(target => ({ targetId: target.id, quality: 'missed', way: 'remembered', easy: false })) } }))).session;
      if (session.mixUp) return session;
      session = (await client.review(client.prepareReviewMutation(session, { kind: 'next' }))).session;
    }
    await anHourLater(native, 'answer/1');
  }
  throw new Error('No miss asked what it was taken for');
}

/** Cards, and answers about them from ten months, better and better. They begin with a whole chapter, so the earliest
 * point rests on as many answers on every day of the year. The answers are written beside the app and read when it
 * starts again. */
export async function learnForMonths(client: RuntimeClient, native: NativeCore, words: readonly string[]) {
  const links: string[] = [];
  for (const word of words) {
    const known = await saveCard(client, word);
    links.push(mainLink(known, `${english}:meaning`));
  }
  const db = new DatabaseSync(path.join(native.profile, 'profile.sqlite3'), { timeout: 5_000 });
  try {
    const save = db.prepare('INSERT INTO event(id,body) VALUES(?,?)');
    const answers = links.length * 60;
    const until = Date.now() - 2 * DAY;
    const from = Math.floor((until - 298 * DAY) / CHAPTER) * CHAPTER;
    db.exec('BEGIN');
    for (let at = 0; at < answers; at += 1) {
      const month = at / answers;
      const luck = createHash('sha256').update(`luck-${at}`).digest()[0] / 256;
      const body = { k: 'answer/1', environment: 'review', rel: { [english]: '1' }, cue: [], scaffolds: [],
        origin: { by: 'earlier', c: at + 1, t: Math.round(from + month * (until - from)), z: 0 }, task: 'asked',
        parts: [{ need: links[at % links.length], got: luck < 0.45 + 0.5 * month ? 'right' : 'wrong', judge: 'check' }] };
      save.run(createHash('sha256').update(`earlier-${at}`).digest('hex').slice(0, 32), JSON.stringify(body));
    }
    // Every view is made again when the app starts, so that these answers count everywhere.
    db.exec('UPDATE here SET rules=0');
    db.exec('COMMIT');
  } finally { db.close(); }
  await native.crashRestart();
}
