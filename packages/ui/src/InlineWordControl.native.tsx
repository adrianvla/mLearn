import { useRef, useState } from 'react';
import { Pressable, View, AccessibilityInfo, findNodeHandle } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type { InlineWordContentProps, InlineWordProps, TextBounds } from './InlineWord.types';
import { PronunciationReading } from './PronunciationReading';
import { spokenWord } from './spokenWord';
import { isKnown, isUnknown, wordColor } from './wordColor';
import { LevelStars } from './LevelStars';
import { divider, surface, surfaceState } from './primitives/Surface';
import { Words } from './primitives/Text';
import { rubyRole } from './readingSegments';
import { useInteractionState } from './primitives/InteractionState';
import type { ResolvedTheme } from '@mlearn/theme';
import { quote, text as say } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';

/** Native has no ruby primitive; each reading/source pair is one flow item. */
export function InlineWordContent({ segments, variant = 'body', status, coloring, presentation, level, starCollapse, marked = false }: InlineWordContentProps) {
  const read = useTexts();
    const { theme } = useUnistyles();
    const content = variant === 'body' || variant === 'listTitle' || variant === 'entryTitle';
    const neutral = content ? theme.colors.text : theme.media.text;
    // A declared coloring owns word color (Knowledge only fades it); the status color is the uncolored fallback.
    const page = content ? theme.colors.surface : theme.media.panel;
    const computed = coloring ? wordColor(coloring, presentation, status, { text: neutral, page }) ?? neutral : undefined;
    const tint = computed ? { color: computed } : null;
    return <View style={[contentStyles.flow, marked && contentStyles.marked(!content)]}>
        {segments.map((segment, index) => segment.reading ?
            <View key={index} accessible accessibilityLabel={read(say('word.withReading', { word: quote(segment.text, null), reading: quote(segment.reading.text, null) }))} style={contentStyles.ruby}>
                {segment.contour ? <PronunciationReading contour={segment.contour}
                    color={computed ?? (isKnown(status) ? content ? theme.feedback.success : theme.media.success
                        : neutral)}
                    variant={rubyRole(variant)} /> :
                    <Words writing style={[contentStyles.reading(variant, status), tint]}>{segment.reading.text}</Words>}
                <Words writing style={[contentStyles.source(variant, status), tint]}>{segment.reading.base ?? segment.text}</Words>
            </View> :
            segment.contour ? <PronunciationReading key={index} contour={segment.contour}
                color={computed ?? (isKnown(status) ? content ? theme.feedback.success : theme.media.success : undefined)}
                variant={variant === 'inspectionTitle' ? 'inspectionReading' : variant} /> :
                <Words writing key={index} style={[contentStyles.source(variant, status), tint]}>{segment.text}</Words>
        )}
        {level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}
    </View>;
}

const contentStyles = StyleSheet.create(theme => ({
    flow: { maxWidth: '100%', flexDirection: 'row', flexWrap: 'wrap', alignItems: 'flex-end', flexShrink: 1 },
    marked: (media: boolean) => ({ ...surfaceState(theme, 'word', 'selected', media), borderRadius: theme.surfaceRoles.word.radius,
        ...divider(theme, 'bottom', 'translation') }),
    ruby: { maxWidth: '100%', alignItems: 'center', flexShrink: 1 },
    source: (variant: NonNullable<InlineWordContentProps['variant']>, status?: string) => ({
        ...theme.typography[variant],
        flexShrink: 1,
        color: wordInk(theme, variant, status),
        ...(variant === 'subtitle' ? { textShadowColor: theme.media.background, textShadowRadius: 4, textShadowOffset: { width: 0, height: 1 } } : {}),
        textDecorationLine: isUnknown(status) || status === 'mixed' ? 'underline' : 'none',
        textDecorationStyle: status === 'mixed' ? 'dotted' : 'solid',
    }),
    reading: (variant: NonNullable<InlineWordContentProps['variant']>, status?: string) => ({
        ...theme.typography[rubyRole(variant)],
        color: wordInk(theme, variant, status),
    }),
}));

/** A word's uncolored ink: content or media text, and the success ink of its surface once it is known. */
function wordInk(theme: ResolvedTheme,
    variant: NonNullable<InlineWordContentProps['variant']>, status?: string) {
    const content = variant === 'body' || variant === 'listTitle' || variant === 'entryTitle';
    return isKnown(status) ? content ? theme.feedback.success : theme.media.success
        : content ? theme.colors.text : theme.media.text;
}

/** A real inline view keeps each word independently reachable by TalkBack/VoiceOver.
 * Nested Text onPress works by touch but collapses into its parent's AX node.
 */
export function InlineWordControl({ text, children, accessibilityLabel, status, onActivate, variant = 'subtitle', level, starCollapse, layout = 'inline' }: InlineWordProps) {
  const read = useTexts();
    const { theme } = useUnistyles();
    const page = variant === 'body' ? theme.colors.surface : theme.media.panel;
    const ref = useRef<View>(null);
    const restoreFocus = () => {
        const tag = findNodeHandle(ref.current);
        if (tag)
            AccessibilityInfo.setAccessibilityFocus(tag);
    };
    const measure = (publish: (bounds: TextBounds) => void) =>
        ref.current?.measureInWindow((x, y, width, height) => publish({ x, y, width, height }));
    const interaction = useInteractionState();
    // An open Inspector holds the word's subscription for as long as it shows this word.
    const [inspections, setInspections] = useState(0);
    const subscribe = () => {
        setInspections(count => count + 1);
        return () => setInspections(count => count - 1);
    };
    const activate = () => measure(bounds => onActivate({ ...bounds, measure, subscribe, restoreFocus }));
    const media = variant !== 'body';
    return <Pressable
      ref={ref}
      {...interaction.handlers}
      accessible
      accessibilityRole="button"
      accessibilityLabel={read(accessibilityLabel ?? spokenWord(text, status))}
      onPress={activate}
      style={[styles.target, layout === 'tile' ? styles.tile : undefined,
        inspections > 0 ? styles.mark('selected', media) : interaction.state.hovered || interaction.state.pressed ? styles.mark('hover', media) : undefined]}>
    {layout === 'tile' ? <View style={styles.tileWord}>
      {children ?? <Words writing style={styles.word(status, variant)}>{text}</Words>}
      {level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}
    </View> : <>
      {children ?? <Words writing style={styles.word(status, variant)}>{text}</Words>}
      {level ? <LevelStars rank={level.rank} page={page} collapse={starCollapse} label={level.label} /> : null}
    </>}</Pressable>;
}
const styles = StyleSheet.create(theme => ({
    target: {
        ...surface(theme, 'bare'),
        minHeight: 44, maxWidth: '100%', flexDirection: 'row', alignItems: 'flex-end'
    },
    tile: { width: '100%', minHeight: 72, padding: theme.spacing.small, justifyContent: 'center', alignItems: 'center' },
    mark: (state: 'hover' | 'selected', media: boolean) => ({ ...surfaceState(theme, 'word', state, media), borderRadius: theme.surfaceRoles.word.radius }),
    tileWord: { maxWidth: '100%', position: 'relative', alignItems: 'center' },
    word: (status: string | undefined, variant: 'subtitle' | 'body') => ({
        ...theme.typography[variant],
        flexShrink: 1,
        ...(variant === 'subtitle' ? { textShadowColor: theme.media.background, textShadowRadius: 4, textShadowOffset: { width: 0, height: 1 } } : {}),
        color: wordInk(theme, variant, status), textDecorationLine: isUnknown(status) || status === 'mixed' ? 'underline' : 'none', textDecorationStyle: status === 'mixed' ? 'dotted' : 'solid'
    })
}));
