import { writeFile } from 'node:fs/promises';
import type { KnowledgeState, KnownItem, MetItem, ReviewEncounter } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';
import { emptyMaterial } from '../../apps/client/src/features/material/content';
import { candidatesOf } from '@mlearn/runtime-client';

export const named = (packageId: string, item: string): MetItem => ({ packageId, expectedRevision: null, item, seen: [] });

/** The state of one link; a looked-up item leaves out the untracked ones. */
export const stateOf = (known: KnownItem, link: string): KnowledgeState =>
  known.states.find(state => state.link === link)?.state ?? 'untracked';

/** The ability that colours text, which the package lists first. */
export async function colouringAbility(client: RuntimeClient, packageId: string) {
  const [ability] = (await client.describeLanguage(packageId)).abilities;
  if (!ability) throw new Error('The package names no ability');
  return ability;
}

export function mainLink(known: KnownItem, ability: string): string {
  const link = known.item.main[ability];
  if (!link) throw new Error(`${known.item.item} has no link for ${ability}`);
  return link;
}

export function testedLink(encounter: ReviewEncounter | null | undefined) {
  const target = encounter?.parts.find(value => value.ability);
  if (!target?.ability) throw new Error('The encounter tests no ability');
  return { link: target.link, ability: target.ability };
}

/** A word as somebody meets it: written in a file, and the package says which item it is. */
export async function meetWord(client: RuntimeClient, file: string, packageId: string, word: string): Promise<KnownItem> {
  await writeFile(file, `${word}\n`);
  const { source } = await client.openDocument(file, packageId);
  const found = (await client.analyzeDocument(source.id, null)).blocks.flatMap(block => block.tokens).flatMap(token => candidatesOf(token));
  if (!found[0]) throw new Error(`${word} was not found`);
  return client.lookUp(named(packageId, found[0].item));
}

/** A card of such a word. */
export async function saveWord(client: RuntimeClient, packageId: string, { item, packageRevision }: KnownItem) {
  const saved = await client.createMaterial(client.prepareMaterial({ ...emptyMaterial(packageId), phrase: item.shown[0]?.v ?? '', itemId: item.item,
    packageRevision, meaning: item.senses?.[0]?.definitions[0] ?? 'meaning' }));
  if (saved.status !== 'saved') throw new Error(`${item.item} was not saved`);
}
