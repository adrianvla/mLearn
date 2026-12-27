import { useId } from 'react';
import { View } from 'react-native';
import Svg, { Defs, LinearGradient, Path, Stop } from 'react-native-svg';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { PronunciationContour } from '@mlearn/contracts';
import { Icon } from './Icon';
import { pill as pillMaterial } from './primitives/Surface';
import { Words } from './primitives/Text';

type Role = 'subtitleRuby' | 'bodyRuby' | 'inspectionRuby' | 'inspectionBodyRuby' | 'inspectionReading' | 'inspectionBody' | 'pronunciationPill' | 'compactPill' | 'subtitle' | 'body' | 'listTitle' | 'entryTitle';

/** Draw package-supplied display heights; no linguistic categories are interpreted. */
export function PronunciationReading({ contour, variant = 'inspectionReading', pill = false, color, compact = false }: {
    readonly contour: PronunciationContour;
    readonly variant?: Role;
    readonly pill?: boolean;
    readonly color?: string;
    readonly compact?: boolean;
}) {
    const last = contour.units[contour.units.length - 1];
    const textVariant = pill ? compact ? 'compactPill' : 'pronunciationPill' : variant;
    const { theme } = useUnistyles();
    const foreground = color ?? (variant === 'body' || variant === 'listTitle' || variant === 'entryTitle' ? theme.colors.text : variant === 'bodyRuby' ? theme.colors.muted
        : variant === 'subtitle' || variant === 'inspectionBody' ? theme.media.text : theme.media.muted);
    return <View testID="pronunciation-reading" style={styles.word(pill, compact)} accessible
        accessibilityLabel={`${contour.reading}. ${contour.label}`}>
        {contour.units.map((unit, index) => <View key={index} style={styles.unit}>
            <HeightLine variant={textVariant} pill={pill} height={unit.height} previous={contour.units[index - 1]?.height ?? unit.height} />
            <Words writing style={[styles.text(textVariant), { color: foreground }]}>{unit.text}</Words>
        </View>)}
        {/* The following particle's height spans one whole mora over the next glyph without taking
            layout space, and fades only near its end so it does not run into the next word's contour. */}
        {last && contour.followingHeight !== null ? <View testID="pronunciation-following"
            style={pill ? styles.unit : styles.tail(theme.typography[variant].fontSize)}>
            <HeightLine variant={textVariant} pill={pill} height={contour.followingHeight} previous={last.height} fade={!pill} />
            {pill ? <View style={styles.marker(textVariant)}>
                <Icon name="sparkle" size={theme.typography[textVariant].fontSize} color={foreground} /></View> : null}
        </View> : null}
    </View>;
}

function HeightLine({ height, previous, variant, pill, fade = false }: {
    readonly height: number;
    readonly previous: number;
    readonly variant: Role;
    readonly pill: boolean;
    readonly fade?: boolean;
}) {
    const { theme } = useUnistyles();
    const id = useId().replaceAll(':', '');
    const y = (value: number) => 1 + (1 - value) * 30;
    const palette = pill ? theme.pronunciation.pill : theme.pronunciation;
    const color = `rgb(${[1, 3, 5].map(offset => {
        const low = Number.parseInt(palette.low.slice(offset, offset + 2), 16);
        const high = Number.parseInt(palette.high.slice(offset, offset + 2), 16);
        return Math.round(low + (high - low) * height);
    }).join(',')})`;
    return <View pointerEvents="none" style={styles.graph(variant, pill)}>
        {/* The rise/fall stroke sits on the unit's edge; unclipped, it is as wide as the level stroke. */}
        <Svg width="100%" height="100%" viewBox="0 0 1 32" preserveAspectRatio="none" aria-hidden style={{ overflow: 'visible' }}>
        <Defs>
            <LinearGradient id={`${id}height`} gradientUnits="userSpaceOnUse" x1={0} y1={1} x2={0} y2={31}>
                <Stop offset="0" stopColor={palette.high} />
                <Stop offset="1" stopColor={palette.low} />
            </LinearGradient>
            <LinearGradient id={`${id}fade`} gradientUnits="userSpaceOnUse" x1={0} y1={0} x2={1} y2={0}>
                <Stop offset="0" stopColor={color} />
                <Stop offset="0.65" stopColor={color} />
                <Stop offset="1" stopColor={color} stopOpacity={0} />
            </LinearGradient>
        </Defs>
        <Path d={`M 0 ${y(previous)} L 0 ${y(height)}`} fill="none" stroke={`url(#${id}height)`}
            strokeWidth={theme.pronunciation.strokeWidth} vectorEffect="non-scaling-stroke" />
        <Path d={`M 0 ${y(height)} L 1 ${y(height)}`} fill="none" stroke={fade ? `url(#${id}fade)` : color}
            strokeWidth={theme.pronunciation.strokeWidth} vectorEffect="non-scaling-stroke" />
        </Svg>
    </View>;
}

const styles = StyleSheet.create(theme => ({
    word: (pill: boolean, compact: boolean) => ({
        maxWidth: '100%', flexDirection: 'row', alignItems: 'stretch',
        ...(pill ? {
            ...pillMaterial(theme, { tone: 'neutral', palette: 'media' }),
            paddingHorizontal: compact ? 10 : theme.spacing.small, paddingVertical: compact ? 5 : theme.spacing.tiny,
        } : {}),
        _web: {
            display: 'inline-flex', verticalAlign: 'baseline',
            ...(pill ? pillMaterial(theme, { tone: 'neutral', palette: 'media' })._web : {}),
        },
    }),
    unit: { position: 'relative', flexShrink: 1 },
    tail: (mora: number) => ({ position: 'absolute', left: '100%', top: 0, bottom: 0, width: mora }),
    marker: (variant: Role) => ({ height: theme.typography[variant].lineHeight, justifyContent: 'center', paddingLeft: 1 }),
    text: (variant: Role) => ({
        ...theme.typography[variant], flexShrink: 1,
        textAlign: 'center',
    }),
    // Pills use their compact reading line; source overlays follow glyph height,
    // not the much larger subtitle line box.
    graph: (variant: Role, pill: boolean) => ({ position: 'absolute',
        top: pill ? 0 : (theme.typography[variant].lineHeight - theme.typography[variant].fontSize) / 2,
        height: theme.typography[variant][pill ? 'lineHeight' : 'fontSize'], left: 0, right: 0, overflow: 'visible' }),
}));
