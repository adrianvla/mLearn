import { View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Text } from '@mlearn/ui/text';
import { Badge } from '@mlearn/ui/badge';
import { PronunciationReading } from '@mlearn/ui/inline-word';
import type { LinguisticPresentation } from '@mlearn/contracts';

export type PronunciationProps = {
    readonly presentation?: LinguisticPresentation | null;
    /** A genuine entry reading for packages without structured contours. */
    readonly reading?: string | null;
    /** The consumer owns its disclosure control; all alternatives remain visible. */
    readonly expanded?: boolean;
    readonly size?: 'default' | 'compact';
    /** Show only package labels, for places that already draw the reading as ruby. */
    readonly labelsOnly?: boolean;
    /** What the marks are drawn on: the Inspector's media glass, or the page. */
    readonly tone?: 'content' | 'media';
    /** The shown title: a plain reading identical to it adds nothing and is omitted. */
    readonly title?: string;
};

/** Static package metadata; no language categories, lookup, or learner state. */
export function Pronunciation({ presentation, reading, expanded = false, size = 'default', labelsOnly = false, tone = 'media', title }: PronunciationProps) {
    // Entries can repeat one pattern under several senses; a learner sees each distinct pattern once.
    const contours = presentation?.contours.filter((contour, index, all) => all.findIndex(other =>
        drawnContour(other) === drawnContour(contour)) === index) ?? [];
    const plain = reading || presentation?.readings.map(span => span.text).join('') || '';
    const readings = !labelsOnly && !contours.length && plain !== '' && plain !== title;
    if (!presentation?.labels.length && (labelsOnly || !contours.length && !readings)) return null;
    return <View style={styles.metadata}>
        {labelsOnly ? null : contours.length ? contours.map(contour =>
            <View key={contour.id} style={styles.alternative}>
                <PronunciationReading contour={contour} pill compact={size === 'compact'} />
                {expanded ? <Text variant="detail" tone={tone} muted selectable>{contour.label} · {contour.attribution}</Text> : null}
            </View>
        ) : !readings ? null : reading ? <Badge label={reading} variant="reading" tone={tone} size={size} selectable /> :
            presentation?.readings.map(span => <View key={`${span.start}-${span.end}`} accessible
                accessibilityLabel={span.text}>
                <Badge label={span.text} variant="reading" tone={tone} size={size} selectable />
            </View>)}
        {expanded && !labelsOnly ? presentation?.readings.map(span =>
            <Text key={`source-${span.start}-${span.end}`} variant="detail" tone={tone} muted selectable>{span.text} · {span.attribution}</Text>
        ) : null}
        {presentation?.labels.map(label => <View key={label.id} style={styles.alternative}
            accessible accessibilityLabel={label.label}>
            <Badge label={label.label} color={label.color} variant="label" tone={tone} size={size} selectable />
            {expanded ? <Text variant="detail" tone={tone} muted selectable>{label.attribution}</Text> : null}
        </View>)}
    </View>;
}

function drawnContour(contour: NonNullable<LinguisticPresentation['contours']>[number]) {
    return JSON.stringify([contour.reading, contour.units.map(unit => [unit.text, unit.height]), contour.followingHeight]);
}

const styles = StyleSheet.create(theme => ({
    metadata: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center', gap: theme.spacing.small },
    alternative: { maxWidth: '100%', gap: theme.spacing.tiny },
}));
