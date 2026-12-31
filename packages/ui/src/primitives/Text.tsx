import { forwardRef, type ReactNode } from 'react';
import { Platform, Text as NativeText, type TextProps as NativeTextProps } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';
import type { Written } from '@mlearn/contracts';
import { useTexts } from '@mlearn/texts/react';
import { isPhrase, type Phrase, type Said, type Worded } from '@mlearn/texts';
import { useShapes, type InWriting } from './Writing';
import { quotedParts, writtenParts } from './writingParts';

type TextRole = keyof ResolvedTheme['typography'];
/** `translation`, `meaning` and `grammar` name a part of an AI explanation in that part's colour. */
type Tone = 'content' | 'media' | 'success' | keyof ResolvedTheme['media']['explanation'];
/** Which part of a text is in a language that is learned: `true` for that of the screen, or a writing tag. */
export type Learned = {
  /** The whole text. */
  readonly writing?: InWriting;
  /** What a text of the interface quotes. Left out: the language of the screen. */
  readonly quotes?: InWriting;
  /** Where a text, given as one string, is in a named writing. */
  readonly written?: readonly Written[];
};
/** What can stand beside a phrase. An element can not: together they are one text, which is where a quotation is looked up. */
type Beside = Said | number | boolean | null | undefined;
type Drawable = Phrase | readonly Beside[] | ReactNode;
type WordsProps = Omit<NativeTextProps, 'children' | 'accessibilityLabel'> & Learned & { readonly children?: Drawable; readonly accessibilityLabel?: Said };
/** Letters in the shapes of their language. Every text a control draws goes through here. */
export const Words = forwardRef<NativeText, WordsProps>(function DrawnWords({ writing, quotes = true, written, style, children, accessibilityLabel, ...props }, ref) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const whole = useShapes(writing);
  const quoted = useShapes(quotes);
  // A phrase says itself what it quotes. Of a text that is not in the catalogue yet the letters have to tell.
  const phrased = hasPhrase(children) ? together(children, read.drawn) : null;
  const text = phrased?.text ?? (writing ? null : plainText(children));
  const stretches = text && (phrased || written?.length) ? writtenParts(text, phrased?.written ?? written ?? []) : null;
  const parts = text && !stretches ? quotedParts(text) : null;
  return <NativeText {...props} accessibilityLabel={read(accessibilityLabel)} {...whole.named} ref={ref} style={[style, whole.font(theme.typography.body)]}>
    {stretches ? stretches.map((part, index) => part.writing ? <Words key={index} writing={part.writing}>{part.text}</Words> : part.text)
      : parts?.some(part => part.quoted) ? parts.map((part, index) => part.quoted
      ? <NativeText key={index} {...quoted.named} style={quoted.font(theme.typography.body)}>{part.text}</NativeText> : part.text) : children as ReactNode}
  </NativeText>;
});
const hasPhrase = (children: Drawable): children is Phrase | readonly Beside[] => isPhrase(children) || Array.isArray(children) && children.some(isPhrase);
/** A phrase, or phrases and values beside each other, as one text. */
function together(children: Phrase | readonly Beside[], word: (given: Said) => Worded): Worded {
  const all = isPhrase(children) ? [children] : children;
  return all.reduce<Worded>((before, child) => {
    const { text, written } = isPhrase(child) ? word(child) : { text: typeof child === 'string' || typeof child === 'number' ? String(child) : '', written: [] };
    const at = new TextEncoder().encode(before.text).length;
    return { text: before.text + text, written: [...before.written, ...written.map(part => ({ ...part, from: part.from + at, to: part.to + at }))] };
  }, { text: '', written: [] });
}
function plainText(children: Drawable): string | null {
  if (typeof children === 'string') return children;
  const all: unknown[] = Array.isArray(children) ? children : [];
  const isPart = (part: unknown) => part === null || part === undefined || typeof part === 'boolean';
  return all.length && all.every(part => isPart(part) || typeof part === 'string' || typeof part === 'number')
    ? all.map(part => isPart(part) ? '' : String(part)).join('') : null;
}
type Props = Omit<WordsProps, 'style' | 'onPress' | 'onLongPress'> & { variant?: TextRole; muted?: boolean; tone?: Tone; align?: 'left' | 'center' | 'right'; tabIndex?: -1 | 0 };
export const Text = forwardRef<NativeText, Props>(function Text({ variant = 'body', muted = false, tone = 'content', align = 'left', tabIndex, ...props }, ref) {
  return <Words {...props} {...(Platform.OS === 'web' && tabIndex !== undefined ? { tabIndex } : {})} ref={ref}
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
