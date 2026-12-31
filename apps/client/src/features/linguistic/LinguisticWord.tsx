import { spokenState } from '@mlearn/ui/word-color';
import { InlineWordControl, InlineWordContent, levelFor } from '@mlearn/ui/inline-word';
import type { LinguisticWordProps } from './LinguisticWord.types';
import { readingSegments, segmentContour } from '@mlearn/ui/reading-segments';
import { useInlineLevelScale, useStarCollapse } from '../../bootstrap/ViewPreferences';
import { useScopedTextColoring } from './textColoringContext';

export type { LinguisticWordProps, LinguisticVariant } from './LinguisticWord.types';

/** Static source remains text; only an actual activation makes it a control. */
export function LinguisticWord({ text, presentation, variant = 'body', activation, labelled = false, status, marked }: LinguisticWordProps) {
    const scale = useInlineLevelScale();
    const starCollapse = useStarCollapse();
    const coloring = useScopedTextColoring();
    const scaled = levelFor(presentation?.levels, scale);
    const level = labelled && presentation?.labels.some(label => label.label === scaled?.label) ? undefined : scaled;
    // Source ruby selects a reading, not an arbitrary pronunciation alternative.
    // Ambiguous variants remain fully available in Inspector.
    const segments = readingSegments(text, presentation?.readings ?? [])
        .map(segment => ({ ...segment, contour: segmentContour(segment, presentation?.contours ?? []) }));
    const content = <InlineWordContent segments={segments} variant={variant} status={activation?.status ?? status} marked={marked} coloring={coloring} presentation={presentation}
        level={activation || variant === 'inspectionBody' ? undefined : level} starCollapse={starCollapse} />;
    if (!activation) return content;
    const readings = presentation?.readings.map(reading => reading.text).join('; ');
    const shown = segments.map(segment => segment.reading?.base ?? segment.text).join('');
    return <InlineWordControl {...activation} text={text} level={level} starCollapse={starCollapse} variant={variant === 'subtitle' ? 'subtitle' : 'body'}
        running={variant === 'subtitle' || variant === 'body' || variant === 'inspectionBody'}
        accessibilityLabel={`${shown}: ${spokenState(activation.status)}${readings ? `. ${readings}` : ''}`}>
        {content}
    </InlineWordControl>;
}
