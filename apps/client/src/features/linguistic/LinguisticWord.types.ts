import type { ComponentProps } from 'react';
import type { LinguisticPresentation } from '@mlearn/contracts';
import type { InlineWord } from '@mlearn/ui/inline-word';

export type LinguisticVariant = 'subtitle' | 'body' | 'listTitle' | 'entryTitle' | 'inspectionTitle';
export type LinguisticWordProps = {
    readonly text: string;
    /** Offsets are relative to text, which must be the untouched package source. */
    readonly presentation?: LinguisticPresentation | null;
    readonly variant?: LinguisticVariant;
    /** The caller shows `presentation.labels` beside the word, so a level already named there is not repeated as stars. */
    readonly labelled?: boolean;
    readonly activation?: Pick<ComponentProps<typeof InlineWord>, 'status' | 'inspectionMode' | 'onActivate' | 'layout'>;
};
