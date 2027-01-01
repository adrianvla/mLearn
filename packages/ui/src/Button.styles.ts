import { StyleSheet } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';
import { extendedHit, pointerLayout } from './primitives/PointerLayout';
import { pill, shape, surface as roleSurface, surfaceInteraction } from './primitives/Surface';
import { compose, interactionFeedback, pressMotion } from './primitives/StylePart';
import { black, css, layer, legibleOn, parseHex, white } from './primitives/Contrast';

export type ButtonVariant = 'primary' | 'secondary' | 'quiet' | 'media' | 'mediaFloating' | 'mediaSelect' | 'mediaSync' | 'mediaClose' | 'pill' | 'navigation' | 'segment' | 'select' | 'disclosure' | 'preview' | 'dictionary'
  /** One choice in a list of alternatives: left-aligned, transparent until selected. */
  | 'option'
  /** A small underlined text action beside metadata, such as a message's time. */
  | 'link'
  /** Flush status-bar item: no outline or fill until hovered. */
  | 'status'
  /** Action inside the touch control capsule: bare on its dark surface, filled only while selected. */
  | 'capsule';
export type ButtonTone = 'neutral' | 'positive' | 'negative' | 'warning' | 'info';
/** `large` sizes a pill up for tablet widths. */
/** `column`: one of equal columns in a row. The column gives the width, so the button keeps next to none of it for itself. */
export type ButtonSize = 'default' | 'compact' | 'row' | 'large' | 'column';
export type ButtonSurface = 'content' | 'media';

/** How a variant is drawn on its ground. Media has one quiet and one raised look: glass, so that a label reads over any
 * picture. An action of full size there stands on a notice of its own and is flat. */
export function drawnAs(variant: ButtonVariant, ground: ButtonSurface, size: ButtonSize, iconOnly: boolean): ButtonVariant {
  if (ground !== 'media') return variant;
  return variant === 'secondary' && size !== 'default' && !iconOnly ? 'media'
    : variant === 'quiet' || variant === 'select' ? 'mediaSelect' : variant;
}

const mediaControl = (variant: ButtonVariant, surface: ButtonSurface) =>
  surface === 'media' || variant.startsWith('media') || variant === 'capsule' || variant === 'dictionary';

/** Action buttons whose label carries their tone (danger, action, success, caution). */
const toned = (variant: ButtonVariant, tone: ButtonTone) => tone === 'warning'
  || tone !== 'neutral' && (variant === 'primary' || variant === 'secondary' || variant === 'quiet' || variant === 'media' || variant === 'mediaFloating');

/** The tones that fill the button too. A destructive action is filled only as the primary action that confirms it;
 * everywhere else it is one action among others and only its words are red. */
const filled = (variant: ButtonVariant, tone: ButtonTone) => toned(variant, tone) && (tone !== 'negative' || variant === 'primary');

/** The red of a destructive action that is not filled. The tone's own ink is made for the tone's fill; here it moves on
 * until it reads on the page or a dialog, at rest and under the pointer. */
function dangerInk(theme: ResolvedTheme, variant: ButtonVariant, media: boolean) {
  const base = layer(media ? theme.media.panel : theme.colors.surface, black);
  const fills = media ? [theme.media.badge, theme.media.hoverChrome] : variant === 'quiet' ? [theme.controls.quiet] : [theme.controls.field, theme.controls.hover];
  const ink = parseHex((media ? theme.media.pills : theme.pills).negative.text) ?? black;
  const toward = !media && theme.shell.light ? black : white;
  return css(fills.reduce((color, fill) => legibleOn(color, toward, layer(fill, base)), legibleOn(ink, toward, base)));
}

/** The label and icon ink. A control drawn on media takes the media ink, whatever its variant, so it matches the
 * media look `root` gives it; `muted` is recessive chrome at rest. */
export function buttonForeground(theme: ResolvedTheme, variant: ButtonVariant, tone: ButtonTone,
  { selected = false, surface = 'content', muted = false }: { readonly selected?: boolean; readonly surface?: ButtonSurface; readonly muted?: boolean } = {}) {
  const media = mediaControl(variant, surface);
  const pills = surface === 'media' ? theme.media.pills : theme.pills;
  return muted ? media ? theme.media.muted : theme.colors.muted
    : variant === 'mediaClose' ? theme.media.closeIcon
    : toned(variant, tone) && !filled(variant, tone) ? dangerInk(theme, variant, media)
    : variant === 'pill' || toned(variant, tone) || variant === 'option' && selected ? pills[tone].text
    // An unselected segment sits on the control track, which muted ink cannot hold at 4.5:1; its raised neighbour marks the choice.
    : variant === 'navigation' && !selected ? media ? theme.media.muted : theme.colors.muted
    : variant === 'dictionary' || variant === 'mediaSync' ? theme.media.muted
    : media ? theme.media.text : theme.colors.text;
}

/** Variants whose pointer height is not the shared control height keep their own and get no hit padding. */
const ownsHeight = (variant: ButtonVariant) => variant === 'status' || variant === 'link' || variant === 'pill' || variant === 'dictionary' || variant === 'mediaSync' || variant === 'mediaClose';

/** Pointer buttons at the shared control height are shorter than a hit target, so the element itself grows past its surface. */
export const extendsHit = (variant: ButtonVariant, size: ButtonSize, touchLayout: boolean) =>
  pointerLayout(touchLayout) && size !== 'row' && !ownsHeight(variant);

/** A blurred surface that extends its hit box draws the blur on a layer of its own: a backdrop filter fills the whole
 * border box, so on the element itself it would show in the transparent hit padding. */
export const layersBackdrop = (variant: ButtonVariant, size: ButtonSize, tone: ButtonTone, iconOnly: boolean, touchLayout: boolean) =>
  (variant === 'media' || variant === 'mediaFloating') && !iconOnly && !filled(variant, tone) && extendsHit(variant, size, touchLayout);

export default StyleSheet.create(theme => ({
  root: (variant: ButtonVariant, size: ButtonSize, tone: ButtonTone, selected: boolean, iconOnly: boolean, touchLayout: boolean, surface: ButtonSurface, iconPosition: 'leading' | 'trailing') => {
    const transparent = variant === 'capsule' || variant === 'navigation' || variant === 'segment' || variant === 'option' || variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'mediaClose'
      || variant === 'status';
    const borderless = variant === 'capsule' || variant === 'segment' || variant === 'navigation' && size === 'row' || variant === 'dictionary' || variant === 'pill' || variant === 'quiet' || variant === 'link' || variant === 'option' || variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'mediaClose'
      || variant === 'status' || variant === 'media' && iconOnly;
    // Icon-only buttons are square: their width is their height.
    const side = (height: number) => iconOnly && variant !== 'dictionary' ? { width: height, minWidth: height, paddingHorizontal: 0 } : {};
    const selectedSurface = selected && (variant === 'capsule' || variant === 'quiet' || variant === 'secondary' || variant === 'navigation' || variant === 'segment');
    const media = mediaControl(variant, surface);
    const tinted = filled(variant, tone);
    const height = touchLayout ? theme.controls.height.touch : size === 'compact' ? theme.controls.height.compact : theme.controls.height.regular;
    const pad = extendsHit(variant, size, touchLayout) ? (theme.controls.height.touch - height) / 2 : 0;
    const radius = variant === 'preview' ? height / 2 : theme.radius;
    // Segments share one track, so their labels keep only a small inset to fit side by side.
    const paddingHorizontal = variant === 'dictionary' ? theme.spacing.comfortable : iconOnly || variant === 'segment' ? theme.spacing.small
        : variant === 'link' ? theme.spacing.tiny : variant === 'status' ? theme.spacing.small * 0.75 : size === 'column' ? theme.spacing.tiny / 2 : size === 'compact' || variant === 'pill' ? theme.spacing.compact : theme.spacing.medium;
    // Every button draws a role's look at the control's shape; the role, not the button, owns fill and outline.
    // Quiet icons (the Inspector's More menu, the player bar, the subtitle arrows, header actions, a dialog's close)
    // have no fill at rest; their hover and press surface still apply. One that is on is brighter, not filled.
    const look = iconOnly ? roleSurface(theme, 'control', { flat: true, media,
      state: selected && variant !== 'mediaSelect' ? 'selected' : undefined, ...(borderless ? { outline: false } : {}),
      ...(variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'quiet' ? { rest: 'quiet' } : {}) })
      : tinted || variant === 'pill' || selected && variant === 'option' ? pill(theme, { tone, palette: surface })
      : selected && variant === 'secondary' ? roleSurface(theme, 'accent', { state: 'selected', flat: true })
      : selectedSurface || selected && variant === 'navigation' && size === 'row'
        ? roleSurface(theme, 'control', { state: 'selected', flat: true, media, ...(borderless ? { outline: false } : {}) })
      : variant === 'preview' ? roleSurface(theme, 'tile', { capsule: true, flat: true })
      // A disclosure is an object you open: it keeps the control's fill and edge at rest.
      : variant === 'select' || variant === 'secondary' || variant === 'disclosure' ? roleSurface(theme, 'control', { flat: true, media })
      : variant === 'primary' ? roleSurface(theme, 'accent', { flat: true })
      : variant === 'dictionary' ? roleSurface(theme, 'overlay', { outline: false, flat: true })
      : variant === 'quiet' || variant === 'link' ? roleSurface(theme, 'quiet', { flat: true })
      : transparent ? roleSurface(theme, 'bare', { outline: borderless ? false : 'reserved' })
      // Dense, because a label on it must read over bright video and white paper.
      : roleSurface(theme, 'popover', { flat: true, fill: 'dense', ...(layersBackdrop(variant, size, tone, iconOnly, touchLayout) ? { layer: 'container' } : {}) });
    const borderColor = 'borderColor' in look && look.borderColor ? look.borderColor : theme.surfaceRoles.control.border;
    return {
      minHeight: size === 'row' ? 64 : 44,
      alignSelf: variant === 'mediaFloating' ? 'flex-start' : variant === 'disclosure' || variant === 'option' ? 'stretch' : undefined,
      width: variant === 'dictionary' ? 300 : undefined,
      minWidth: variant === 'mediaSelect' ? 56 : variant === 'select' && size !== 'compact' ? 166 : iconOnly || !pointerLayout(touchLayout) ? 44 : undefined,
      paddingVertical: theme.spacing.small,
      paddingHorizontal,
      ...(size !== 'row' ? side(44) : {}),
      justifyContent: iconOnly ? 'center' : variant === 'navigation' || variant === 'option' || variant === 'disclosure' && iconPosition === 'leading' ? 'flex-start'
        : variant === 'select' || variant === 'dictionary' || variant === 'disclosure' ? 'space-between' : 'center',
      alignItems: 'center',
      flexDirection: 'row', gap: size === 'row' ? theme.spacing.compact : variant === 'status' ? theme.spacing.tiny : variant === 'pill' && size === 'compact' ? theme.spacing.tiny * 1.5 : theme.spacing.small,
      maxWidth: variant === 'option' ? undefined : '100%',
      // As tall as the column with the longest word.
      ...(size === 'column' ? { flexGrow: 1 } : {}),
      ...look,
      ...(variant === 'preview' ? {} : shape(theme, variant === 'status' ? 'popover' : 'control')),
      ...(variant === 'capsule' ? shape(theme, 'control', { capsule: true }) : {}),
      ...(borderless ? { borderWidth: 0 } : {}),
      _web: {
        ...look._web,
        // The themed ring is the only focus indicator; the browser's own outline never draws.
        outlineStyle: 'none',
        ...(variant === 'status' || variant === 'link' ? { minHeight: touchLayout ? theme.controls.height.touch : 24, paddingVertical: 0, ...side(touchLayout ? theme.controls.height.touch : 24) }
          : size !== 'row' ? { minHeight: height + 2 * pad, paddingVertical: theme.spacing.tiny, ...side(height) } : {}),
        ...(pad ? { ...extendedHit(pad, radius, borderless ? undefined : borderColor),
          paddingHorizontal: paddingHorizontal + (borderless ? 0 : 1) } : {}),
        ...(variant === 'pill' ? {
          minHeight: touchLayout ? 44 : 32, paddingVertical: 5,
          ...(size === 'compact' ? { minHeight: touchLayout ? 44 : 28, paddingVertical: 5, paddingHorizontal: 6 } : {}),
          ...(size === 'column' ? { minHeight: touchLayout ? 44 : 28 } : {}),
          ...(size === 'large' ? { minHeight: 56, paddingVertical: 8 } : {}),
        } : {}),
        ...(variant === 'dictionary' ? { minHeight: touchLayout ? 44 : 30, paddingVertical: 0 } : {}),
        ...(variant === 'mediaSync' || variant === 'mediaClose' ? { minHeight: touchLayout ? 44 : 40,
          minWidth: iconOnly || variant === 'mediaClose' ? touchLayout ? 44 : 40 : 100 * theme.textScale,
          paddingVertical: 5, paddingHorizontal: 5, ...side(touchLayout ? 44 : 40) } : {}),
      },
    };
  },
  // In a sidebar of a fixed width a long name wraps; its icon stays whole.
  wholeIcon: { flexShrink: 0 },
  // A word that is longer than its place breaks inside it. Over the label and not in it: a second `_web` there would take
  // the substitute fonts of the text role away.
  breaking: { minWidth: 0, _web: { overflowWrap: 'anywhere' as const, hyphens: 'auto' as const } },
  label: (variant: ButtonVariant, size: ButtonSize, tone: ButtonTone, selected: boolean, surface: ButtonSurface) => ({
    ...theme.typography[variant === 'mediaSync' ? 'subtitleOffset' : variant === 'dictionary' ? 'dictionaryMeaning'
      : variant === 'option' && surface === 'media' && size !== 'compact' ? 'inspectionBody'
      : variant === 'disclosure' || variant === 'option' ? size === 'compact' ? 'compactAction' : 'action'
      : variant === 'navigation' ? 'navigation' : variant === 'select' ? 'caption' : variant === 'status' || variant === 'link' ? 'detail'
      : variant === 'pill' ? size === 'compact' || size === 'column' ? 'compactPill' : size === 'large' ? 'gradeAction' : 'knowledgeAction' : variant === 'media' || variant === 'mediaFloating' || variant === 'mediaSelect' ? 'mediaAction'
      : size === 'default' ? 'action' : 'compactAction'],
    ...(variant === 'link' ? { textDecorationLine: 'underline' as const } : {}),
    ...(size === 'column' ? { textAlign: 'center' as const } : {}),
    flexShrink: 1, ...(variant === 'dictionary' ? { flex: 1, minWidth: 0 } : {}),
    color: buttonForeground(theme, variant, tone, { selected, surface }),
  }),
  // The same surface as the button's own; it covers the button's outline, so it draws that too.
  // Behind the icon too: an SVG is not positioned, so a positioned layer would otherwise be painted over it.
  // It covers the button's own fill, so it takes the hover fill too.
  backdrop: (hovered: boolean) => ({ position: 'absolute', zIndex: -1, top: 0, bottom: 0, left: 0, right: 0,
    ...roleSurface(theme, 'popover', { flat: true, fill: 'dense', state: hovered ? 'hover' : undefined }), ...shape(theme, 'control') }),
  // The surface reaches past the list on both sides, so the list itself starts where the text above it does.
  outdent: { marginHorizontal: -theme.spacing.compact },
  items: { flex: 1, minWidth: 0 },
  // Muted beside a bare choice; muted ink does not hold 4.5:1 on the lifted fill of a control, where its lighter weight sets it apart.
  detail: (variant: ButtonVariant, surface: ButtonSurface) => ({ ...theme.typography.dictionaryReading, flexShrink: 1, maxWidth: '40%',
    color: buttonForeground(theme, variant, 'neutral', { surface, muted: variant === 'navigation' || variant === 'dictionary' }) }),
  rowCopy: { flex: 1, minWidth: 0 },
  rowTitle: { ...theme.typography.listTitle, color: theme.colors.text },
  // Beside the title, on its line.
  rowMeta: { ...theme.typography.detail, lineHeight: theme.typography.listTitle.lineHeight, color: theme.colors.muted, flexShrink: 0, alignSelf: 'flex-start' },
  rowDetail: { ...theme.typography.caption, color: theme.colors.muted },
  // Neighbours overlap by one border so a joined row draws a single divider.
  joined: (position: 'start' | 'middle' | 'end') => ({
    ...(position !== 'start' ? { borderTopLeftRadius: 0, borderBottomLeftRadius: 0, marginLeft: -1 } : {}),
    ...(position !== 'end' ? { borderTopRightRadius: 0, borderBottomRightRadius: 0 } : {}),
  }),
  // The surface role's hover, press motion, focus ring and disabled fade, layered in that order.
  interaction: (variant: ButtonVariant, tone: ButtonTone, surface: ButtonSurface, iconOnly: boolean, selected: boolean, open: boolean, hitPad: boolean, hovered: boolean, pressed: boolean, focused: boolean, disabled: boolean) => {
    const state = { hovered, pressed, focused, disabled };
    const media = mediaControl(variant, surface);
    // A word preview is dimmed over video at rest; keyboard focus raises it like hover so its text reads.
    const surfaceState = variant === 'dictionary' ? { ...state, hovered: hovered || focused } : state;
    return compose(
      surfaceInteraction(theme, surfaceState, (variant === 'quiet' || variant === 'link') && !media && (iconOnly || !filled(variant, tone)) ? { role: 'quiet' }
        : iconOnly ? { role: 'control', media, padded: hitPad, open }
        : filled(variant, tone) || variant === 'pill' || variant === 'option' && selected ? { pill: { tone, palette: surface }, open }
        : variant === 'dictionary' ? { role: 'overlay', media }
        // Rows, segments and options are alternatives: hover stays below the selection and keeps muted ink legible.
        : variant === 'navigation' || variant === 'segment' || variant === 'option' ? { role: 'choice', media, selected }
        : { role: variant === 'primary' ? 'accent'
          : variant === 'media' || variant === 'mediaFloating' || variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'mediaClose' || variant === 'capsule'
            ? 'popover' : 'control', media, padded: hitPad, open }).style,
      pressMotion(state).style,
      interactionFeedback(theme, state).style);
  },
}));
