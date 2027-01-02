import type { PropsWithChildren } from 'react';
import type { CSSProperties } from 'react';
import type { DocumentAppearance, DocumentFlow, LinguisticPresentation } from '@mlearn/contracts';
import { text as say, type Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import type { InlineDocumentFlow, InlineWordProps } from './InlineWord.types';
import { DocumentWordContent, InlineWordElement } from './InlineWordElement.web';
import { readingSegments } from './readingSegments';
import { spokenWord } from './spokenWord';
import { wordColor } from './wordColor';
import { levelFor } from './levelFor';
import { LEVEL_STARS } from './LevelStars.types';
import type { DocumentWriting } from './primitives/Writing';

export type SourceThumbnail = {
    readonly uri: string;
    readonly width: number;
    readonly height: number;
};

export function DocumentWord({ text, label, presentation, display, status, sourceStart, highlighted, hiddenText = false, onActivate }: {
    readonly text: string;
    /** The whole word when this element shows only part of it (publisher ruby splits a word). */
    readonly label?: string;
    readonly presentation?: LinguisticPresentation | null;
    readonly display: InlineDocumentFlow;
    /** Left out for a word nothing is known about. */
    readonly status: string | undefined;
    readonly sourceStart: number;
    readonly highlighted: boolean;
    readonly hiddenText?: boolean;
    readonly onActivate: InlineWordProps['onActivate'];
}) {
    const readings = presentation?.readings.map(reading => reading.text).join('; ');
    // A declared coloring owns word color (Knowledge only fades it); the status color is the uncolored fallback.
    const tint = !hiddenText && display.coloring ? wordColor(display.coloring, presentation, status,
        { text: display.color, page: display.background }) ?? display.color : undefined;
    const content = <DocumentWordContent segments={readingSegments(text, presentation?.readings ?? [])}
        documentFlow={display} sourceStart={sourceStart} highlighted={highlighted} hiddenText={hiddenText} />;
    return <InlineWordElement running={!hiddenText} text={text} status={status} onActivate={onActivate} documentFlow={display}
        inspectionMode={display.inspectionMode} look={display.word} page={display.background}
        level={hiddenText ? undefined : levelFor(presentation?.levels, display.inlineLevelScale)}
        starCollapse={display.starCollapse}
        color={hiddenText ? 'transparent' : tint ?? display.color} knownColor={hiddenText ? 'transparent' : tint ?? display.knownColor}
        accessibilityLabel={spokenWord(label ?? text, status, readings)}>
        {content}
    </InlineWordElement>;
}

export function DocumentFigure({ uri, alt, error, room, caption, writing, muted, onLoad, onError, onThumbnail }: {
    readonly uri: string | null;
    /** The space on its page, which it never exceeds with its caption. */
    readonly room?: { readonly width: number; readonly height: number };
    readonly alt: string;
    readonly error: Said;
    readonly caption: { readonly fontSize: number; readonly lineHeight: number; readonly fontWeight: CSSProperties['fontWeight']; readonly _web: { readonly fontFamily: string } };
    readonly writing: DocumentWriting;
    readonly muted: string;
    readonly onLoad: () => void;
    readonly onError: () => void;
    readonly onThumbnail: (thumbnail: SourceThumbnail) => void;
}) {
    // With its height known in advance the picture takes only the width it is drawn in, so text can stand beside it.
    const read = useTexts();
    const captionRoom = alt ? Math.ceil(alt.length / 40) * caption.lineHeight : 0;
    return <figure lang={writing.lang} style={{ ...(room === undefined ? {} : { display: 'flex', flexDirection: 'column', maxWidth: room.width, maxHeight: room.height }), margin: 0, writingMode: 'horizontal-tb', color: muted,
        fontFamily: writing.theme, fontSize: caption.fontSize,
        lineHeight: `${caption.lineHeight}px`, fontWeight: caption.fontWeight }}>
        {uri ? <img src={uri} alt={alt} crossOrigin="anonymous"
            onLoad={event => {
                onLoad();
                const image = event.currentTarget;
                if (!image.naturalWidth || !image.naturalHeight) return;
                const scale = Math.min(1, 128 / image.naturalWidth, 160 / image.naturalHeight);
                const canvas = document.createElement('canvas');
                canvas.width = Math.max(1, Math.round(image.naturalWidth * scale));
                canvas.height = Math.max(1, Math.round(image.naturalHeight * scale));
                const context = canvas.getContext('2d');
                if (!context) return;
                context.drawImage(image, 0, 0, canvas.width, canvas.height);
                onThumbnail({ uri: canvas.toDataURL('image/png'), width: canvas.width, height: canvas.height });
            }} onError={onError}
            style={{ display: 'block', maxWidth: '100%', maxHeight: room === undefined ? '80vh' : Math.max(1, room.height - captionRoom), minHeight: 0, alignSelf: 'center', objectFit: 'contain', margin: '0 auto' }} />
            : <figcaption role={error ? 'alert' : 'status'}>{read(error || say('image.loading'))}</figcaption>}
        {alt ? <figcaption style={{ textAlign: room === undefined ? undefined : 'center' }}>{alt}</figcaption> : null}
    </figure>;
}

/** CSS owns authored document flow. Yoga's horizontal ruby stacks cannot stand
 * in for vertical text, punctuation rotation or cross-occurrence source ruby.
 * All values are accepted presentation data supplied by the containing app.
 */
export function InlineDocumentBlock({ children, appearance, flow, display, kind, page }: PropsWithChildren<{
    readonly appearance: DocumentAppearance;
    readonly flow: DocumentFlow;
    readonly display: InlineDocumentFlow & { readonly writing: DocumentWriting; readonly textScale: number;
        readonly caption: Parameters<typeof DocumentFigure>[0]['caption']; readonly muted: string };
    readonly kind: string;
    readonly page: number | null;
}>) {
    const read = useTexts();
    const heading = /^h[1-6]$/.test(kind) ? Number(kind.slice(1)) : null;
    return <section lang={display.writing.lang} role={heading ? 'heading' : kind === 'li' ? 'listitem' : undefined}
        aria-level={heading ?? undefined}
        style={{
            writingMode: flow, textOrientation: 'mixed', whiteSpace: 'pre-wrap', overflowWrap: 'anywhere',
            fontFamily: display.writing[appearance.font === 'serif' ? 'serif' : appearance.font === 'sans' ? 'sans' : 'theme'],
            fontSize: appearance.fontSize * display.textScale,
            // Between two columns stand a word's stars and the next column's readings (0.45em): the columns keep room for both.
            lineHeight: flow === 'horizontal-tb' || display.inlineLevelScale === null ? appearance.lineHeight
                : `max(${appearance.lineHeight}em, calc(1.45em + ${LEVEL_STARS.sizes.medium.star + 4}px))`,
            // In a column a word's own box is as wide as its letters, so its readings and stars both start there.
            ...(flow === 'horizontal-tb' ? {} : { '--mlearn-word-line': 1 }), letterSpacing: appearance.letterSpacing,
            fontWeight: heading ? 600 : 400, color: display.color,
            margin: 0, padding: 0, maxWidth: '100%',
            height: flow === 'horizontal-tb' ? undefined : '100%',
        }}>{page !== null ? <header lang="" aria-label={read(say('pdf.originalPage', { page: page + 1 }))}
            style={{ writingMode: 'horizontal-tb', marginBlockEnd: 12, color: display.muted,
                fontFamily: display.caption._web.fontFamily, fontSize: display.caption.fontSize,
                lineHeight: `${display.caption.lineHeight}px`, fontWeight: display.caption.fontWeight }}>
            {read(say('source.page', { page: page + 1 }))}
        </header> : null}{children}</section>;
}
