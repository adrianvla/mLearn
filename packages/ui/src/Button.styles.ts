import { StyleSheet } from 'react-native-unistyles';
import { Platform } from 'react-native';
import type {} from '@mlearn/theme/runtime';
import type { ResolvedTheme } from '@mlearn/theme';

export type ButtonVariant = 'primary' | 'secondary' | 'quiet' | 'media' | 'mediaFloating' | 'mediaSelect' | 'mediaSync' | 'mediaClose' | 'pill' | 'navigation' | 'segment' | 'select' | 'disclosure' | 'preview' | 'dictionary'
  /** Flush status-bar item: no outline or fill until hovered. */
  | 'status';
export type ButtonTone = 'neutral' | 'positive' | 'negative' | 'warning' | 'info';
export type ButtonSize = 'default' | 'compact' | 'row';
export type ButtonSurface = 'content' | 'media';

/** Action buttons carry their tone (danger, action, success, caution) in their fill, outline and label. */
const toned = (variant: ButtonVariant, tone: ButtonTone) => tone === 'warning'
  || tone !== 'neutral' && (variant === 'primary' || variant === 'secondary' || variant === 'quiet' || variant === 'media' || variant === 'mediaFloating');

export function buttonForeground(theme: ResolvedTheme, variant: ButtonVariant, tone: ButtonTone, selected = false, surface: ButtonSurface = 'content') {
  const pills = surface === 'media' ? theme.media.pills : theme.pills;
  return variant === 'mediaClose' ? theme.media.closeIcon
    : variant === 'pill' || toned(variant, tone) ? pills[tone].text
    : (variant === 'navigation' || variant === 'segment') && !selected ? theme.colors.muted
    : variant === 'dictionary' || variant === 'mediaSync' ? theme.media.muted
    : variant === 'disclosure' ? surface === 'media' ? theme.media.text : theme.colors.text
    : variant === 'media' || variant === 'mediaFloating' || variant === 'mediaSelect' ? theme.media.text : theme.colors.text;
}

/** Variants whose pointer height is not the shared control height keep their own and get no hit padding. */
const ownsHeight = (variant: ButtonVariant) => variant === 'status' || variant === 'pill' || variant === 'dictionary' || variant === 'mediaSync' || variant === 'mediaClose';

/** Pointer buttons at the shared control height are shorter than a hit target, so a padded pressable surrounds them. */
export const paddedHit = (variant: ButtonVariant, size: ButtonSize, touchLayout: boolean) =>
  Platform.OS === 'web' && !touchLayout && size !== 'row' && !ownsHeight(variant);

export default StyleSheet.create(theme => ({
  /**
   * The pressable is the real hit box: padded to the touch height and pulled back by the same margin, so the
   * flow footprint stays the visible surface (`root`) while the element itself measures at least 44 px.
   */
  hit: (variant: ButtonVariant, size: ButtonSize, touchLayout: boolean) => {
    const visual = size === 'compact' ? theme.controls.height.compact : theme.controls.height.regular;
    const pad = (theme.controls.height.touch - visual) / 2;
    return {
      width: variant === 'dictionary' ? 300 : undefined,
      minWidth: variant === 'mediaSelect' ? 56 : variant === 'select' && size !== 'compact' ? 166 : undefined,
      maxWidth: '100%',
      alignSelf: variant === 'mediaFloating' ? 'flex-start' : variant === 'disclosure' ? 'stretch' : undefined,
      paddingVertical: pad, marginVertical: -pad,
      _web: { outlineStyle: 'none' },
    };
  },
  focus: { _web: { outlineWidth: 2, outlineStyle: 'solid', outlineColor: theme.colors.accent, outlineOffset: 2 } },
  root: (variant: ButtonVariant, size: ButtonSize, tone: ButtonTone, selected: boolean, iconOnly: boolean, touchLayout: boolean, surface: ButtonSurface, iconPosition: 'leading' | 'trailing') => {
    const pills = surface === 'media' ? theme.media.pills : theme.pills;
    const transparent = variant === 'quiet' || variant === 'navigation' || variant === 'segment' || variant === 'disclosure' || variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'mediaClose'
      || variant === 'status' || variant === 'media' && iconOnly;
    const borderless = variant === 'segment' || variant === 'navigation' && size === 'row' || variant === 'dictionary' || variant === 'pill' || variant === 'quiet' || variant === 'disclosure' || variant === 'mediaSelect' || variant === 'mediaSync' || variant === 'mediaClose'
      || variant === 'status' || variant === 'media' && iconOnly;
    // Icon-only buttons are square: their width is their height.
    const side = (height: number) => iconOnly && variant !== 'dictionary' ? { width: height, minWidth: height, paddingHorizontal: 0 } : {};
    const selectedSurface = selected && (variant === 'quiet' || variant === 'secondary' || variant === 'navigation' || variant === 'segment');
    const tinted = toned(variant, tone);
    const height = touchLayout ? theme.controls.height.touch : size === 'compact' ? theme.controls.height.compact : theme.controls.height.regular;
    return {
      minHeight: size === 'row' ? 72 : 44,
      ...(paddedHit(variant, size, touchLayout) ? { flexGrow: 1, alignSelf: 'stretch' }
        : { alignSelf: variant === 'mediaFloating' ? 'flex-start' : variant === 'disclosure' ? 'stretch' : undefined }),
      width: variant === 'dictionary' ? 300 : undefined,
      minWidth: variant === 'mediaSelect' ? 56 : variant === 'select' && size !== 'compact' ? 166 : iconOnly || touchLayout || Platform.OS !== 'web' ? 44 : undefined,
      paddingVertical: theme.spacing.small,
      paddingHorizontal: variant === 'dictionary' ? theme.spacing.comfortable : variant === 'disclosure' ? 0 : iconOnly ? theme.spacing.small
        : variant === 'status' ? theme.spacing.small * 0.75 : size === 'compact' || variant === 'pill' ? theme.spacing.compact : theme.spacing.medium,
      ...(size !== 'row' ? side(44) : {}),
      justifyContent: iconOnly ? 'center' : variant === 'navigation' || variant === 'disclosure' && iconPosition === 'leading' ? 'flex-start'
        : variant === 'select' || variant === 'dictionary' || variant === 'disclosure' ? 'space-between' : 'center',
      alignItems: 'center',
      flexDirection: 'row', gap: variant === 'status' ? theme.spacing.tiny : theme.spacing.small, maxWidth: '100%',
      borderRadius: variant === 'preview' ? 999 : variant === 'status' ? theme.radius / 2 : theme.radius,
      borderWidth: borderless ? 0 : 1,
      borderColor: tinted ? pills[tone].top : selected && variant === 'secondary' ? theme.colors.accent
        : variant === 'navigation' && !selected ? 'transparent'
        : variant === 'preview' ? theme.controls.outline
        : variant === 'primary' ? theme.colors.accent : variant === 'media' || variant === 'mediaFloating' ? theme.media.border : theme.colors.border,
      // A selected toggle must not read as an unselected field (dark themes give both the same tint).
      backgroundColor: tinted ? pills[tone].surface : selected && variant === 'navigation' && size === 'row' ? theme.surfaces.secondary
        : selected && variant === 'secondary' ? `${theme.colors.accent.slice(0, 7)}2E` : selectedSurface ? theme.controls.selected
        : variant === 'preview' ? theme.surfaces.glass
        : variant === 'select' || variant === 'secondary' ? theme.controls.field
        : transparent ? 'transparent' : variant === 'pill' ? pills[tone].surface
        : variant === 'primary' ? `${theme.colors.accent.slice(0, 7)}1F`
        : variant === 'dictionary' ? theme.media.panel : theme.media.chrome,
      _web: {
        ...(variant === 'quiet' && !iconOnly && !tinted ? { backdropFilter: theme.controls.backdrop,
          backgroundColor: theme.controls.quiet } : {}),
        ...(variant === 'status' ? { minHeight: touchLayout ? theme.controls.height.touch : 24, paddingVertical: 0, ...side(touchLayout ? theme.controls.height.touch : 24) }
          : size !== 'row' ? { minHeight: height, paddingVertical: theme.spacing.tiny, ...side(height) } : {}),
        ...(variant === 'pill' ? {
          backgroundImage: `linear-gradient(${pills[tone].top}, ${pills[tone].surface})`,
          boxShadow: 'inset 0 1px 0 #FFFFFF08',
          minHeight: touchLayout ? 44 : 32, paddingVertical: 5,
          ...(size === 'compact' ? { minHeight: touchLayout ? 44 : 28, paddingVertical: 5, paddingHorizontal: 10 } : {}),
        } : {}),
        ...(variant === 'dictionary' ? { minHeight: touchLayout ? 44 : 30, paddingVertical: 0,
          backgroundColor: theme.media.translucentPanel, backdropFilter: theme.media.backdrop } : {}),
        ...(variant === 'mediaSync' || variant === 'mediaClose' ? { minHeight: touchLayout ? 44 : 40,
          minWidth: iconOnly || variant === 'mediaClose' ? touchLayout ? 44 : 40 : 100 * theme.textScale,
          paddingVertical: 5, paddingHorizontal: 5, ...side(touchLayout ? 44 : 40) } : {}),
      },
    };
  },
  label: (variant: ButtonVariant, size: ButtonSize, tone: ButtonTone, selected: boolean, surface: ButtonSurface) => ({
    ...theme.typography[variant === 'mediaSync' ? 'subtitleOffset' : variant === 'dictionary' ? 'dictionaryMeaning'
      : variant === 'disclosure' ? surface === 'media' ? 'inspectionBody' : size === 'compact' ? 'compactAction' : 'action'
      : variant === 'navigation' ? 'navigation' : variant === 'select' ? 'caption' : variant === 'status' ? 'detail'
      : variant === 'pill' ? size === 'compact' ? 'compactPill' : 'knowledgeAction' : variant === 'media' || variant === 'mediaFloating' || variant === 'mediaSelect' ? 'mediaAction'
      : size === 'default' ? 'action' : 'compactAction'],
    flexShrink: 1, ...(variant === 'dictionary' ? { flex: 1, minWidth: 0 } : {}),
    color: buttonForeground(theme, variant, tone, selected, surface),
  }),
  detail: { ...theme.typography.dictionaryReading, flexShrink: 1, maxWidth: '40%', color: theme.media.muted },
  rowCopy: { flex: 1, minWidth: 0, gap: theme.spacing.tiny },
  rowHeading: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small },
  rowTitle: { ...theme.typography.listTitle, color: theme.colors.text, flex: 1, minWidth: 0 },
  rowMeta: { ...theme.typography.detail, color: theme.colors.muted, flexShrink: 0 },
  rowDetail: { ...theme.typography.caption, color: theme.colors.muted },
  disabled: { opacity: 0.5 },
  // Neighbours overlap by one border so a joined row draws a single divider.
  joined: (position: 'start' | 'middle' | 'end') => ({
    ...(position !== 'start' ? { borderTopLeftRadius: 0, borderBottomLeftRadius: 0, marginLeft: -1 } : {}),
    ...(position !== 'end' ? { borderTopRightRadius: 0, borderBottomRightRadius: 0 } : {}),
  }),
  hover: (variant: ButtonVariant, tone: ButtonTone, surface: ButtonSurface) => ({
    backgroundColor: toned(variant, tone) ? (surface === 'media' ? theme.media.pills : theme.pills)[tone].top : variant === 'primary' ? `${theme.colors.accent.slice(0, 7)}33`
      : variant === 'pill' ? (surface === 'media' ? theme.media.pills : theme.pills)[tone].top
      : variant === 'mediaFloating' ? theme.media.border
      : variant === 'mediaSync' || variant === 'mediaClose' ? theme.media.actionHover
      : variant === 'media' || variant === 'mediaSelect' || variant === 'disclosure' ? theme.media.badge : theme.controls.hover,
    _web: variant === 'pill' ? { filter: 'brightness(1.08)' } : {},
  }),
  pressed: { transform: [{ scale: 0.98 }] },
}));
