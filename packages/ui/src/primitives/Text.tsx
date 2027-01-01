import { forwardRef, useImperativeHandle, useRef, type ReactNode } from 'react';
import { Platform, Text as NativeText, type TextProps as NativeTextProps } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';
import type { Written } from '@mlearn/contracts';
import { useTexts } from '@mlearn/texts/react';
import { isPhrase, type Part, type Phrase, type Said, type Worded } from '@mlearn/texts';
import { useFitting } from './fitting';
import { useGround } from './Ground';
import { inLanguage, useShapes, useWritingTag, type InWriting } from './Writing';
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
  // A phrase says itself what it quotes. Of what came in from outside, as of a text without a key, the letters have to tell.
  const spoken = hasPhrase(children) ? together(children, read.drawn) : null;
  const text = spoken || writing ? null : plainText(children);
  const stretches: readonly Part[] | null = spoken ?? (text && written?.length ? writtenParts(text, written) : text ? [{ text, writing: null, given: true }] : null);
  // Where every word of it is missing in the language of the interface, the text as a whole is English.
  const own = spoken?.filter(part => !part.writing && !part.given) ?? [];
  const isEnglish = own.length > 0 && own.every(part => part.english);
  return <NativeText {...props} accessibilityLabel={read(accessibilityLabel)} {...whole.named} {...(isEnglish ? english : {})} ref={ref} style={[style, whole.font(theme.typography.body)]}>
    {stretches ? joined(stretches.flatMap((stretch, at) => stretch.writing ? <Words key={at} writing={stretch.writing}>{stretch.text}</Words>
      : stretch.english && !isEnglish ? <NativeText key={at} {...english}>{stretch.text}</NativeText> : !stretch.given ? stretch.text : quotedParts(stretch.text).map((part, index) => part.quoted
        ? <NativeText key={`${at} ${index}`} {...quoted.named} style={quoted.font(theme.typography.body)}>{part.text}</NativeText> : part.text))) : children as ReactNode}
  </NativeText>;
});
const english = inLanguage('en');
/** Words side by side are one piece of text: a browser spaces letters within a piece, not across two. */
const joined = (pieces: readonly ReactNode[]): readonly ReactNode[] => pieces.reduce<ReactNode[]>((all, piece) => {
  const last = all.at(-1);
  return typeof piece === 'string' && typeof last === 'string' ? [...all.slice(0, -1), last + piece] : [...all, piece];
}, []);
const hasPhrase = (children: Drawable): children is Phrase | readonly Beside[] => isPhrase(children) || Array.isArray(children) && children.some(isPhrase);
/** A phrase, or phrases and values beside each other, as one text. */
const together = (children: Phrase | readonly Beside[], word: (given: Said) => Worded): readonly Part[] =>
  (isPhrase(children) ? [children] : children).flatMap(child => isPhrase(child) || typeof child === 'string' ? word(child).parts
    : typeof child === 'number' ? [{ text: String(child), writing: null }] : []);
function plainText(children: Drawable): string | null {
  if (typeof children === 'string') return children;
  const all: unknown[] = Array.isArray(children) ? children : [];
  const isPart = (part: unknown) => part === null || part === undefined || typeof part === 'boolean';
  return all.length && all.every(part => isPart(part) || typeof part === 'string' || typeof part === 'number')
    ? all.map(part => isPart(part) ? '' : String(part)).join('') : null;
}
type Props = Omit<WordsProps, 'style' | 'onPress' | 'onLongPress'> & { variant?: TextRole; muted?: boolean; tone?: Tone; align?: 'left' | 'center' | 'right'; tabIndex?: -1 | 0 };
/** Roles that show one word large. A word too long for its place takes the next step, and breaks only at the last. */
const steps: { readonly [Role in TextRole]?: readonly TextRole[] } = {
  reviewCueTablet: ['reviewCueTablet', 'reviewCue', 'reviewExampleTablet', 'reviewExample', 'reviewFocused'],
  reviewCue: ['reviewCue', 'reviewExampleTablet', 'reviewExample', 'reviewFocused'],
  reviewExampleTablet: ['reviewExampleTablet', 'reviewExample', 'reviewFocused'],
  reviewExample: ['reviewExample', 'reviewFocused'],
  reviewFocusedTablet: ['reviewFocusedTablet', 'reviewExample', 'reviewFocused'],
  reviewFocused: ['reviewFocused'],
};
export const Text = forwardRef<NativeText, Props>(function Text({ variant = 'body', ...props }, ref) {
  const roles = steps[variant];
  return roles ? <LargeText {...props} roles={roles} ref={ref} /> : <RoleText {...props} variant={variant} ref={ref} />;
});
const LargeText = forwardRef<NativeText, Omit<Props, 'variant'> & { readonly roles: readonly TextRole[] }>(function LargeText({ roles, ...props }, ref) {
  const { theme } = useUnistyles();
  const target = useRef<NativeText>(null);
  useImperativeHandle(ref, () => target.current as NativeText);
  const { step, breaks, onTextLayout } = useFitting(target, roles.map(role => theme.typography[role].fontSize), plainText(props.children) ?? '');
  // Only a named language has rules for its syllables. The page's own would be the wrong ones.
  const named = useWritingTag(props.writing) !== null || !!props.written?.length;
  return <RoleText {...props} variant={roles[step]!} breaks={breaks && named} onTextLayout={onTextLayout} ref={target} />;
});
const RoleText = forwardRef<NativeText, Props & { readonly breaks?: boolean }>(function RoleText({ variant = 'body', muted = false, tone: asked, align = 'left', tabIndex, breaks, ...props }, ref) {
  const ground = useGround();
  const tone = asked ?? ground;
  return <Words {...props} {...(Platform.OS === 'android' && breaks ? { android_hyphenationFrequency: 'full' as const } : {})} {...(Platform.OS === 'web' && tabIndex !== undefined ? { tabIndex } : {})} ref={ref}
    style={[styles.text(variant, muted, tone, ground === 'media', align), steps[variant] && styles.bounded, breaks && styles.hyphenated, tabIndex === -1 && styles.focusTarget]} />;
});
/** The roles drawn on media, a subtitle and the Inspector's: they take the media inks in every theme. */
export const textOnMedia = (variant: string) => variant === 'subtitle' || variant.startsWith('inspection');
const styles = StyleSheet.create((theme) => ({
  text: (variant: TextRole, muted: boolean, tone: Tone, onMedia: boolean, align: 'left' | 'center' | 'right') => ({
    ...theme.typography[variant],
    color: tone === 'success' ? onMedia || textOnMedia(variant) ? theme.media.success : theme.feedback.success
      : tone === 'translation' || tone === 'meaning' || tone === 'grammar' ? theme.media.explanation[tone].ink
      : tone === 'media' || textOnMedia(variant) ? (muted ? theme.media.muted : theme.media.text) : (muted ? theme.colors.muted : theme.colors.text),
    textAlign: align,
    ...(variant === 'subtitle' ? { textShadowColor: theme.media.background, textShadowRadius: 4, textShadowOffset: { width: 0, height: 1 } } : {}),
  }),
  bounded: { maxWidth: '100%' },
  hyphenated: { _web: { hyphens: 'auto' } },
  // A tabIndex -1 heading only receives programmatic focus when a panel opens; it is not a control to outline.
  focusTarget: { _web: { outlineStyle: 'none' } },
}));
