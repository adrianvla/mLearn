import type { Item, MetItem } from '@mlearn/contracts';

/** How a looked-up item is called, and how it sounds where the title does not say so. */
export const title = (item: Item) => item.shown[0]?.v ?? '';
export const sound = (item: Item) => item.shown[1]?.v ?? null;
export const meaning = (item: Item) => item.senses?.[0]?.definitions.join('; ') ?? '';

/** The look-up of a word a text can mean, with everything the package said about where it was met. */
export const metItem = (packageId: string, revision: string | undefined, { item, seen, hints }: Pick<MetItem, 'item' | 'hints'> & { readonly seen: readonly string[] }): MetItem =>
    ({ packageId, expectedRevision: revision ?? null, item, seen: [...seen], ...hints && { hints: [...hints] } });
