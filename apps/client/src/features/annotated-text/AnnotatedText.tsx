import { useRef, type ReactNode } from 'react';
import { Platform, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { type InspectionMode, type TextAnchor, type TextBounds } from '@mlearn/ui/inline-word';
import { Text } from '@mlearn/ui/text';
import type { CueAnalysis, OccurrenceKnowledge, AnalyzedToken } from '@mlearn/contracts';
import { LinguisticWord, LanguageScope } from '../linguistic';
import { candidatesOf, isWord } from '@mlearn/runtime-client';
/** Presentation only. One native batch owns analysis and all target projections. */
export function AnnotatedText({ analysis, rawText, annotations, onInspect, inspectionMode, variant = 'subtitle', packageId, marked }: {
    analysis: (Pick<CueAnalysis, 'tokens'> & { readonly cue?: Pick<CueAnalysis['cue'], 'index'> }) | null;
    rawText: string;
    annotations: (Pick<OccurrenceKnowledge, 'tokenStart' | 'status'> & { readonly cueIndex?: number })[];
    /** Without it the words are shown with their marks and colours but are no controls. */
    onInspect?: (token: AnalyzedToken, anchor: TextAnchor) => void;
    inspectionMode?: InspectionMode;
    variant?: 'subtitle' | 'body' | 'inspectionBody';
    /** The words of this range, in the tokens' own offsets, are filled and underlined. */
    marked?: Pick<AnalyzedToken, 'start' | 'end'>;
    /** The analysing package, whose declared coloring these words take. */
    packageId?: string;
}) {
    const paragraph = useRef<View>(null);
    const align = variant === 'subtitle' ? 'center' : 'left';
    if (!analysis)
        return <LanguageScope packageId={packageId}><Text variant={variant} align={align} writing>{rawText}</Text></LanguageScope>;
    const native = Platform.OS !== 'web';
    function inspect(token: AnalyzedToken, anchor: TextAnchor) {
        if (process.env.EXPO_PUBLIC_MLEARN_METRICS === '1')
            console.info(`annotation-ui phase=inspect_action timestamp_ms=${Date.now()}`);
        const measure = (publish: (bounds: TextBounds) => void) => anchor.measure(word => {
            const node = paragraph.current;
            node?.measureInWindow((_x, y, _width, height) => {
                if (paragraph.current === node) publish({ ...word, y, height });
            });
        });
        // Horizontal placement follows the occurrence; vertical clearance keeps
        // its entire authored cue readable, including preceding subtitle lines.
        measure(bounds => onInspect?.(token, { ...bounds, measure, subscribe: anchor.subscribe, restoreFocus: anchor.restoreFocus }));
    }
    function segment(token: AnalyzedToken, text: string, key: string) {
        // Nothing is known about a word without an entry, so it has no state and no colour.
        const status = candidatesOf(token).length ? annotations.find(a => (a.cueIndex === undefined || a.cueIndex === analysis?.cue?.index)
            && a.tokenStart === token.start)?.status ?? 'untracked' : undefined;
        return <LinguisticWord
    key={key}
    text={text}
    presentation={text === token.text ? token.presentation : undefined}
    variant={variant}
    status={status}
    marked={!!marked && token.start < marked.end && token.end > marked.start}
    activation={onInspect && isWord(token) ? {
        inspectionMode, status,
        onActivate: anchor => inspect(token, anchor),
    } : undefined} />;
    }
    if (!native)
        return <LanguageScope packageId={packageId}><View ref={paragraph} testID="annotated-text" style={styles.paragraph}><Text
      accessible={false}
      variant={variant} align={align} writing>{analysis.tokens.map(token => segment(token, token.text, String(token.start)))}</Text></View></LanguageScope>;
    // Yoga takes a ruby view's baseline from its first text (the reading).
    // Source-box bottoms align words and punctuation, not reading baselines.
    // Explicit rows preserve authored newlines, including blank lines.
    const lines: ReactNode[][] = [[]];
    for (const token of analysis.tokens) {
        token.text.split('\n').forEach((text, index) => {
            if (index)
                lines.push([]);
            if (text)
                lines[lines.length - 1].push(segment(token, text, `${token.start}-${index}`));
        });
    }
    return <LanguageScope packageId={packageId}><View ref={paragraph} testID="annotated-text" style={styles.paragraph}>{lines.map((line, index) => <View
        key={index}
        style={styles.nativeLine(variant)}>{line}</View>)}</View></LanguageScope>;
}
const styles = StyleSheet.create(theme => ({
    paragraph: {
        alignSelf: 'stretch'
    }, nativeLine: (variant: 'subtitle' | 'body' | 'inspectionBody') => ({
        flexDirection: 'row', flexWrap: 'wrap', justifyContent: variant === 'subtitle' ? 'center' : 'flex-start', alignItems: 'flex-end', minHeight: 44 * theme.textScale
    })
}));
