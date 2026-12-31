import type { ComponentProps } from 'react';
import type { LinguisticPresentation } from '@mlearn/contracts';
import type { InlineWordControl } from '@mlearn/ui/inline-word';

/** `inspectionBody` is a sentence quoted inside a panel: the panel's mark stands where level stars would, so it has none. */
export type LinguisticVariant = 'subtitle' | 'body' | 'listTitle' | 'entryTitle' | 'inspectionTitle' | 'inspectionBody';
export type LinguisticWordProps = {
    readonly text: string;
    /** Offsets are relative to text, which must be the untouched package source. */
    readonly presentation?: LinguisticPresentation | null;
    readonly variant?: LinguisticVariant;
    /** The caller shows `presentation.labels` beside the word, so a level already named there is not repeated as stars. */
    readonly labelled?: boolean;
    /** Knowledge of a word that is only shown; an activation brings its own. */
    readonly status?: string;
    readonly marked?: boolean;
    readonly activation?: Pick<ComponentProps<typeof InlineWordControl>, 'status' | 'inspectionMode' | 'onActivate' | 'layout'>;
};
