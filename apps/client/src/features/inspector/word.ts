import type { Description, Item, MaterialContent, MetItem } from '@mlearn/contracts';

/** How a looked-up item is called. */
export const title = (item: Item) => item.shown[0]?.v ?? '';
/** What a voice reads aloud of a saved word: the reading it was saved with, or its own writing where a voice can say that. */
export const spokenOf = ({ sound, phrase }: Pick<MaterialContent, 'sound' | 'phrase'>, { channels }: Pick<Description, 'channels'>) =>
    channels.some(channel => channel.heard === 'written') ? sound || phrase : sound;
/** What says its first meaning. */
export const meaning = (item: Item): readonly string[] => item.senses?.[0]?.texts ?? [];

/** The look-up of a word a text can mean, with everything the package said about where it was met. */
export const metItem = (packageId: string, revision: string | undefined, { item, seen, hints }: Pick<MetItem, 'item' | 'hints'> & { readonly seen: readonly string[] }): MetItem =>
    ({ packageId, expectedRevision: revision ?? null, item, seen: [...seen], ...hints && { hints: [...hints] } });
