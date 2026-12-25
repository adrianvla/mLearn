import { forwardRef } from 'react';
import { Platform, Text as NativeText, type TextProps as NativeTextProps } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';

type TextRole = keyof ResolvedTheme['typography'];
/** `translation`, `meaning` and `grammar` name a part of an AI explanation in that part's colour. */
type Tone = 'content' | 'media' | 'success' | keyof ResolvedTheme['media']['explanation'];
type Props = Omit<NativeTextProps, 'style' | 'onPress' | 'onLongPress'> & { variant?: TextRole; muted?: boolean; tone?: Tone; align?: 'left' | 'center' | 'right'; tabIndex?: -1 | 0 };
export const Text = forwardRef<NativeText, Props>(function Text({ variant = 'body', muted = false, tone = 'content', align = 'left', tabIndex, ...props }, ref) {
  return <NativeText {...props} {...(Platform.OS === 'web' && tabIndex !== undefined ? { tabIndex } : {})} ref={ref}
    style={[styles.text(variant, muted, tone, align), tabIndex === -1 && styles.focusTarget]} />;
});
/** The roles drawn on media, a subtitle and the Inspector's: they take the media inks in every theme. */
export const textOnMedia = (variant: string) => variant === 'subtitle' || variant.startsWith('inspection');
const styles = StyleSheet.create((theme) => ({
  text: (variant: TextRole, muted: boolean, tone: Tone, align: 'left' | 'center' | 'right') => ({
    ...theme.typography[variant],
    color: tone === 'success' ? textOnMedia(variant) ? theme.media.success : theme.feedback.success
      : tone === 'translation' || tone === 'meaning' || tone === 'grammar' ? theme.media.explanation[tone].ink
      : tone === 'media' || textOnMedia(variant) ? (muted ? theme.media.muted : theme.media.text) : (muted ? theme.colors.muted : theme.colors.text),
    textAlign: align,
    ...(variant === 'subtitle' ? { textShadowColor: theme.media.background, textShadowRadius: 4, textShadowOffset: { width: 0, height: 1 } } : {}),
  }),
  // A tabIndex -1 heading only receives programmatic focus when a panel opens; it is not a control to outline.
  focusTarget: { _web: { outlineStyle: 'none' } },
}));
