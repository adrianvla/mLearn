import type { InlineLevel } from '@mlearn/contracts';

/** A scale id, `null` for no level marks, or `undefined` for the language's own scale. */
export type LevelScaleChoice = string | null | undefined;

/** A package lists a word's levels with its own primary scale first. */
export function levelFor(levels: readonly InlineLevel[] | null | undefined, choice: LevelScaleChoice): InlineLevel | undefined {
    if (choice === undefined) return levels?.[0];
    return choice === null ? undefined : levels?.find(level => level.scaleId === choice);
}
