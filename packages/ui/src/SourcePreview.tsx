import { useState } from 'react';
import { Image, Platform, Pressable, View } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Text } from './Text';
import type { SourceThumbnail } from './InlineWordDocument';
export type { SourceThumbnail } from './InlineWordDocument';

/** A source preview is itself the navigation target, not a second action card. */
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
  const [hovered, setHovered] = useState(false);
  const [focused, setFocused] = useState(false);
  const counter = page ?? ordinal;
  const label = page === null ? `Read ${Array.from(text.slice(0, 160)).slice(0, 80).join('')}`
    : `Page ${page + 1}${marked ? ', text recognized' : ''}`;
  return <Pressable accessibilityRole="button" accessibilityLabel={label}
    {...(Platform.OS === 'web' ? { 'aria-pressed': selected } : {})}
    accessibilityState={{ selected, disabled }} disabled={disabled} onPress={onPress}
    onHoverIn={() => setHovered(true)} onHoverOut={() => setHovered(false)}
    onFocus={() => setFocused(true)} onBlur={() => setFocused(false)}
    style={({ pressed }) => [styles.preview, selected && styles.selected,
      !disabled && (hovered || pressed) && styles.hover, focused && styles.focus,
      disabled && styles.disabled]}>
    {thumbnail ? <View style={styles.frame}><Image source={{ uri: thumbnail.uri }} resizeMode="contain"
      style={styles.image(thumbnail.width / thumbnail.height)} accessibilityLabel={text} accessibilityIgnoresInvertColors /></View>
      : <View style={styles.copy}><Text variant="detail" numberOfLines={9}>{text}</Text></View>}
    {counter !== null ? <View style={styles.counter}>
      {Platform.OS === 'web' ? <View pointerEvents="none" style={styles.counterMaterial} /> : null}
      <Text variant="detail" tone="media">{counter + 1}</Text></View> : null}
    {marked ? <View style={styles.mark} testID="source-preview-recognized" /> : null}
  </Pressable>;
}

const styles = StyleSheet.create(theme => ({
  preview: { minHeight: 44, minWidth: 44, overflow: 'hidden', position: 'relative',
    borderWidth: 1, borderColor: theme.colors.border, borderRadius: theme.radius,
    backgroundColor: theme.surfaces.glass },
  // An image page sits centred on the reader's own dark canvas, whatever its shape.
  frame: { flexGrow: 1, minHeight: 44, justifyContent: 'center', backgroundColor: theme.media.background },
  image: (aspect: number) => ({ width: '100%', aspectRatio: aspect }),
  // Every text passage is the same page-shaped card, so the rail reads as pages.
  copy: { aspectRatio: 3 / 4, padding: theme.spacing.small, paddingBottom: theme.spacing.large },
  // Glass over the page: the shared translucent media material with the standard border.
  counter: { position: 'absolute', right: theme.spacing.tiny, bottom: theme.spacing.tiny,
    minWidth: 22, alignItems: 'center', paddingHorizontal: theme.spacing.tiny + 1, borderRadius: theme.radius / 2,
    overflow: 'hidden', borderWidth: 1, borderColor: theme.media.border, backgroundColor: theme.media.chrome,
    _web: { backgroundColor: 'transparent' } },
  counterMaterial: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    backgroundColor: theme.media.translucentPanel, _web: { backdropFilter: theme.media.backdrop } },
  mark: { position: 'absolute', top: theme.spacing.tiny, right: theme.spacing.tiny,
    width: 8, height: 8, borderRadius: 4, backgroundColor: theme.pills.info.text },
  selected: { borderColor: theme.colors.accent, borderWidth: 2 },
  hover: { backgroundColor: theme.surfaces.secondary },
  focus: { _web: { outlineWidth: 2, outlineStyle: 'solid',
    outlineColor: theme.colors.accent, outlineOffset: -2 } },
  disabled: { opacity: 0.5 },
}));
