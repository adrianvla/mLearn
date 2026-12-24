import type { KnowledgeState, KnownItem, MetItem, ReviewEncounter } from '@mlearn/contracts';
import type { RuntimeClient } from '@mlearn/runtime-client';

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
  const target = encounter?.targets.find(value => value.ability);
  if (!target?.ability) throw new Error('The encounter tests no ability');
  return { link: target.link, ability: target.ability };
}
