import { Image, Platform, Pressable, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import { text as sayable } from '@mlearn/texts';
import { Text } from './primitives/Text';
import { OnSurface } from './primitives/Ground';
import { useInteractionState } from './primitives/InteractionState';
import { compose, interactionFeedback, pressMotion } from './primitives/StylePart';
import { indicator, surface, surfaceInteraction } from './primitives/Surface';
import type { SourceThumbnail } from './InlineWordDocument';
export type { SourceThumbnail } from './InlineWordDocument';

/** A source preview is itself the navigation target, not a second action tile. */
export function SourcePreview({ text, thumbnail, page, ordinal = null, selected, marked = false, disabled, onPress }: {
  readonly text: string;
  readonly thumbnail?: SourceThumbnail;
  readonly page: number | null;
  /** Zero-based passage number, counted when the source has no pages. */
  readonly ordinal?: number | null;
  readonly selected: boolean;
  readonly marked?: boolean;
  readonly disabled: boolean;
  readonly onPress: () => void;
}) {
  const read = useTexts();
  const interaction = useInteractionState(disabled);
  const { hovered, pressed, focused, disabled: blocked } = interaction.state;
  const counter = page ?? ordinal;
  const label = page === null ? sayable('source.read', { excerpt: Array.from(text.slice(0, 160)).slice(0, 80).join('') })
    : sayable(marked ? 'source.pageRecognized' : 'source.page', { page: page + 1 });
  return <Pressable accessibilityRole="button" accessibilityLabel={read(label)}
    {...(Platform.OS === 'web' ? { 'aria-pressed': selected } : {})}
    accessibilityState={{ selected, disabled: blocked }} disabled={blocked} onPress={onPress} {...interaction.handlers}
    style={[styles.preview, selected && styles.selected, styles.interaction(selected, hovered, pressed, focused, blocked)]}><OnSurface role="tile">
    {thumbnail ? <View style={styles.frame}><Image source={{ uri: thumbnail.uri }} resizeMode="contain"
      style={styles.image(thumbnail.width / thumbnail.height)} accessibilityLabel={text} accessibilityIgnoresInvertColors /></View>
      : <View style={styles.copy}><Text variant="detail" writing numberOfLines={9}>{text}</Text></View>}
    {counter !== null ? <View style={styles.counter}>
      {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.counterBackdrop} /> : null}
      <OnSurface role="popover"><Text variant="detail">{counter + 1}</Text></OnSurface></View> : null}
    {marked ? <View style={styles.mark} testID="source-preview-recognized" /> : null}
  </OnSurface></Pressable>;
}

const styles = StyleSheet.create(theme => ({
  preview: { minHeight: 44, minWidth: 44, overflow: 'hidden', position: 'relative',
    ...surface(theme, 'tile') },
  // An image page sits centred on the reader's own dark canvas, whatever its shape.
  frame: { flexGrow: 1, minHeight: 44, justifyContent: 'center', ...surface(theme, 'stage') },
  image: (aspect: number) => ({ width: '100%', aspectRatio: aspect }),
  // Every text passage is the same page-shaped tile, so the rail reads as pages.
  copy: { aspectRatio: 3 / 4, padding: theme.spacing.small, paddingBottom: theme.spacing.large },
  // Glass over the page: the shared translucent media look with the standard border.
  counter: { position: 'absolute', right: theme.spacing.tiny, bottom: theme.spacing.tiny,
    minWidth: 22, alignItems: 'center', paddingHorizontal: theme.spacing.tiny + 1,
    overflow: 'hidden', ...surface(theme, 'popover', { layer: 'container' }) },
  // Over a white page the light translucent fill leaves the number unreadable; the dense fill keeps it at 4.5:1.
  counterBackdrop: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    ...surface(theme, 'popover', { layer: 'backdrop', fill: 'dense' }) },
  mark: { position: 'absolute', top: theme.spacing.tiny, right: theme.spacing.tiny,
    width: 8, height: 8, ...indicator(theme, 'accent', { round: true }) },
  selected: surface(theme, 'tile', { state: 'selected' }),
  interaction: (selected: boolean, hovered: boolean, pressed: boolean, focused: boolean, disabled: boolean) => {
    const state = { hovered, pressed, focused, disabled };
    return compose(surfaceInteraction(theme, state, { role: 'tile', selected }).style, pressMotion(state).style, interactionFeedback(theme, state).style);
  },
}));
