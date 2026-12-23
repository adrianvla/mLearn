import type { Item } from '@mlearn/contracts';

/** How a looked-up item is called, and how it sounds where the title does not say so. */
export const title = (item: Item) => item.shown[0]?.v ?? '';
export const sound = (item: Item) => item.shown[1]?.v ?? null;
export const meaning = (item: Item) => item.senses?.[0]?.definitions.join('; ') ?? '';
