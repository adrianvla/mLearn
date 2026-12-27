import { useUnistyles } from 'react-native-unistyles';
import type { InlineWordContentProps, InlineWordProps } from './InlineWord.types';
import { DocumentWordContent, InlineWordElement, WordInLine } from './InlineWordElement.web';
import { PronunciationReading } from './PronunciationReading';
import { isKnown, wordColor } from './wordColor';
import { LevelStars } from './LevelStars.web';
import { markedWord, wordMaterial } from './primitives/Surface';
import { useShapes } from './primitives/Writing';
import { rubyRole } from './readingSegments';

export function InlineWordContent(props: InlineWordContentProps) {
    if (props.documentFlow) return <DocumentWordContent {...props} />;
    return <ThemedWordContent {...props} />;
}

function ThemedWordContent({ segments, variant = 'body', status, coloring, presentation, level, starCollapse, marked = false }: InlineWordContentProps) {
    const { theme } = useUnistyles();
    const { named, font } = useShapes(true);
    const { _web: sourceWeb, ...source } = theme.typography[variant];
    const { _web: rubyWeb, ...ruby } = theme.typography[rubyRole(variant)];
    // A reading has its word's colour whether or not it carries a pitch contour.
    const content = variant === 'body' || variant === 'listTitle' || variant === 'entryTitle';
    const neutral = content ? theme.colors.text : theme.media.text;
    // A declared coloring owns word color (Knowledge only fades it); the status color is the uncolored fallback.
    const page = content ? theme.colors.surface : theme.media.panel;
    const color = coloring ? wordColor(coloring, presentation, status, { text: neutral, page }) ?? neutral
        : isKnown(status) ? content ? theme.feedback.success : theme.media.success : neutral;
    // A word with a reading brings its own line box, as a word in its button does; else its letters sink to the bottom of the text's.
    const running = variant === 'body' || variant === 'subtitle' || variant === 'inspectionBody';
    const box = !!level || segments.some(segment => segment.reading || running && segment.contour);
    const word = <span {...named} data-marked={marked || undefined} style={{
        display: box ? 'inline-block' : undefined, position: level ? 'relative' : undefined,
        ...source, ...sourceWeb, ...font(theme.typography[variant]), lineHeight: `${source.lineHeight}px`,
        color,
        whiteSpace: 'pre-wrap', overflowWrap: 'anywhere',
        ...(marked ? markedWord(theme, content ? 'content' : 'media') : {}),
        // A close dark outline keeps subtitles legible over bright frames; the soft shadow lifts them.
        ...(variant === 'subtitle' ? { textShadow: [0, 0, 1].map(blur => `0 0 ${blur + 1.5}px ${theme.media.background}`)
            .concat(`0 1px 4px ${theme.media.background}`).join(', ') } : {}),
    }}>{segments.map((segment, index) => segment.reading ? <ruby key={index} style={{
        display: 'inline-flex', flexDirection: 'column-reverse', alignItems: 'center', maxWidth: '100%', verticalAlign: 'bottom',
    }}>
        <span style={{ minWidth: 0, width: '100%', maxWidth: '100%', whiteSpace: 'pre-wrap', wordBreak: 'break-all' }}>{segment.reading.base ?? segment.text}</span><rp>(</rp><rt style={{
            ...ruby, ...rubyWeb, ...font(theme.typography[rubyRole(variant)]), display: 'block', maxWidth: '100%', lineHeight: `${ruby.lineHeight}px`,
        }}>
            {segment.contour ? <PronunciationReading contour={segment.contour} color={color}
                variant={rubyRole(variant)} /> : segment.reading.text}
        </rt><rp>)</rp>
    </ruby> : segment.contour ? <PronunciationReading key={index} contour={segment.contour}
        color={color}
        variant={variant === 'inspectionTitle' ? 'inspectionReading' : variant} /> : segment.text)}
        {level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}</span>;
    return box && running ? <WordInLine>{word}</WordInLine> : word;
}

export function InlineWordControl(props: InlineWordProps) {
    if (props.documentFlow) return <InlineWordElement {...props} color={props.documentFlow.color} knownColor={props.documentFlow.knownColor}
        material={props.documentFlow.word} page={props.documentFlow.background} />;
    return <ThemedWordControl {...props} />;
}
function ThemedWordControl(props: InlineWordProps) {
    const { theme } = useUnistyles();
    const { named } = useShapes(true);
    const content = props.variant === 'body';
    return <InlineWordElement {...props} lang={named.lang} color={content ? theme.colors.text : theme.media.text}
        knownColor={content ? theme.feedback.success : theme.media.success}
        material={wordMaterial(theme, content ? 'content' : 'media')} page={content ? theme.colors.surface : theme.media.panel} />;
}
