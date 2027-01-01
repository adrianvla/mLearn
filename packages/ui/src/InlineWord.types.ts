import type { ReactNode } from 'react';
import type { InlineLevel, LinguisticPresentation, PronunciationContour, StarCollapse, TextColoring } from '@mlearn/contracts';
import type { Said } from '@mlearn/texts';
import type { LevelScaleChoice } from './levelFor';
import type { WordLook } from './primitives/DocumentSurface';

type Box = { x: number; y: number; width: number; height: number };
type Area = { readonly measureInWindow: (publish: (x: number, y: number, width: number, height: number) => void) => void };
/** `line` is the whole line or column of the text the word stands in, where the renderer knows it. */
export type TextBounds = Box & { line?: Box };
export type TextAnchor = TextBounds & {
    measure: (publish: (bounds: TextBounds) => void) => void;
    subscribe?: (onLayout: () => void) => () => void;
    restoreFocus: () => void;
    /** Horizontal content area the inspection panel stays within, e.g. beside a docked sidebar. */
    region?: { readonly x: number; readonly width: number };
    /** Beside the source, what a floating panel leaves free as well, such as the field the learner writes in. */
    keepFree?: () => Area | null;
    /** The source's own header above the text, which a panel next to its line on a narrow window leaves free as well. */
    sourceHeader?: () => Area | null;
};
export type InspectionMode = 'click' | 'immediate' | 'delayed' | 'modifier';
/** Accepted display values for a document/WebView, not a second theme owner. */
export type InlineDocumentFlow = {
    readonly color: string;
    readonly knownColor: string;
    /** The page behind the words: coloured words keep their contrast against it. */
    readonly background: string;
    /** How a word shows hover, press, keyboard focus and its open Inspector (`wordLook`). */
    readonly word: WordLook;
    readonly selectionColor?: string;
    readonly inlineLevelScale?: LevelScaleChoice;
    readonly starCollapse?: StarCollapse;
    readonly inspectionMode?: InspectionMode;
    /** The active package's word coloring; absent keeps the neutral and known colors. */
    readonly coloring?: TextColoring | null;
};
export type InlineWordProps = {
    readonly text: string;
    /** Presentation only; children must not contain nested controls. */
    readonly children?: ReactNode;
    readonly accessibilityLabel?: Said;
    /** Missing where the place claims none. */
    readonly status?: string;
    readonly inspectionMode?: InspectionMode;
    readonly variant?: 'subtitle' | 'body';
    readonly layout?: 'inline' | 'tile';
    /** The word stands among others in lines that wrap, not alone in a row or a tile. */
    readonly running?: boolean;
    readonly onActivate: (anchor: TextAnchor) => void;
    readonly documentFlow?: InlineDocumentFlow;
    readonly level?: InlineLevel;
    readonly starCollapse?: StarCollapse;
};
export type InlineWordContentProps = {
    readonly segments: readonly {
        readonly text: string;
        readonly reading?: { readonly text: string; readonly attribution: string; readonly base?: string | null };
        readonly contour?: PronunciationContour;
        /** Authored ruby can span several independently actionable occurrences. */
        readonly content?: ReactNode;
    }[];
    readonly variant?: 'subtitle' | 'body' | 'listTitle' | 'entryTitle' | 'inspectionTitle' | 'inspectionBody';
    /** The word a panel is about, in text that is not itself a control. */
    readonly marked?: boolean;
    readonly status?: string;
    /** The active package's coloring and this word's presentation; a resolved color replaces the status color. */
    readonly coloring?: TextColoring | null;
    readonly presentation?: LinguisticPresentation | null;
    readonly level?: InlineLevel;
    readonly starCollapse?: StarCollapse;
    readonly documentFlow?: InlineDocumentFlow;
    readonly sourceStart?: number;
    readonly highlighted?: boolean;
    /** Image hit areas keep original pixels rather than repainting OCR glyphs. */
    readonly hiddenText?: boolean;
};
