import { forwardRef, useImperativeHandle, useRef, type ReactNode } from 'react';
import { Platform, Pressable, View, useWindowDimensions, type PressableProps } from 'react-native';
import { useUnistyles } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import { text, type Said } from '@mlearn/texts';
import styles, { buttonForeground, drawnAs, extendsHit, layersBackdrop, type ButtonVariant, type ButtonTone, type ButtonSize, type ButtonSurface } from './Button.styles';
import { BulletList } from './BulletList';
import { Icon, type IconName } from './Icon';
import { Key } from './Key';
import { BackdropLayer } from './primitives/BackdropLayer';
import { useGround } from './primitives/Ground';
import { useTooltip } from './primitives/Tooltip';
import { useInteractionState } from './primitives/InteractionState';
import { chainHandlers, tooltipContent } from './primitives/StylePart';
import { useFormFactor } from './primitives/FormFactor';
import { Words, type Learned } from './primitives/Text';
import type { InWriting } from './primitives/Writing';

/** `writing` is about the label, `quotes` about every text of the button. */
export type ButtonProps = Omit<PressableProps, 'children' | 'style' | 'accessibilityLabel' | 'accessibilityHint' | 'accessibilityValue'> & Learned & {
  label: Said;
  accessibilityLabel?: Said;
  accessibilityHint?: Said;
  accessibilityValue?: { readonly text?: Said };
  /** The same as `writing`, for the detail. */
  detailWriting?: InWriting;
  /** An `option` that stands for several short lines shows them as a list that lines up with the text around it;
   * the label still names it. */
  items?: readonly Said[];
  detail?: Said;
  /** Keyboard key that triggers this action, shown as a keycap. */
  shortcut?: string;
  description?: Said;
  meta?: Said;
  busy?: boolean;
  size?: ButtonSize;
  variant?: ButtonVariant;
  tone?: ButtonTone;
  surface?: ButtonSurface;
  icon?: IconName;
  /** What a `row` shows in place of an icon, such as the avatar of a person. */
  leading?: ReactNode;
  iconOnly?: boolean;
  iconPosition?: 'leading' | 'trailing';
  /** Hover hint. Icon-only buttons show their name without one. */
  tooltip?: Said;
  /** Position inside a row of buttons that share one outline. */
  joined?: 'start' | 'middle' | 'end';
  /** The label stays on one line, for a heading of any length. */
  singleLine?: boolean;
  /** Secondary chrome: muted until the pointer reaches it. */
  recessive?: boolean;
};

export const Button = forwardRef<View, ButtonProps>(function Button({ label, items, detail, shortcut, description, meta, busy = false, disabled = false, variant: asked = 'primary', size = 'default', tone = 'neutral', surface: ownSurface, icon: ownIcon, leading, iconOnly = false, iconPosition, tooltip, joined, singleLine = false, recessive = false, writing, quotes, detailWriting, accessibilityValue, accessibilityRole = 'button', onHoverIn, onHoverOut, onPressIn, onPressOut, onFocus, onBlur, ...props }, ref) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const ground = useGround();
  const surface = ownSurface ?? ground;
  const variant = drawnAs(asked, surface, size, iconOnly);
  const target = useRef<View>(null);
  useImperativeHandle(ref, () => target.current as View);
  // A touch device keeps the 44 px target at any width; only a pointer window gets the denser controls.
  const narrow = useWindowDimensions().width < 720;
  const touchLayout = useFormFactor() !== 'desktop' || narrow;
  const interaction = useInteractionState(disabled || busy, target);
  const { hovered, pressed, focused, disabled: blocked } = interaction.state;
  const state = { ...props.accessibilityState, disabled: blocked, busy };
  // A disclosure always shows which way it opens.
  const icon = ownIcon ?? (variant === 'disclosure' ? state.expanded ? 'chevronDown' : 'chevronRight' : undefined);
  const resolvedIconPosition = iconPosition ?? (variant === 'disclosure'
    || (icon === 'chevronRight' || icon === 'chevronDown') && state.expanded !== undefined ? 'trailing' : 'leading');
  const selected = state.selected === true;
  // Such a trigger stays set in while what it opened is showing, also when a list under the pointer took the pointer away.
  const open = state.expanded === true && (variant === 'select' || variant === 'mediaSelect' || variant === 'status' || variant === 'pill');
  const row = variant === 'navigation' && size === 'row';
  const name = props.accessibilityLabel ?? label;
  const iconSize = row ? 40 : variant === 'pill' && size === 'compact' ? 16 : variant === 'mediaSync' || variant === 'mediaClose' ? 20 : !iconOnly && (variant === 'select' || variant === 'mediaSelect' || variant === 'status') ? 14 : size === 'default' && variant !== 'navigation' || variant === 'capsule' ? 20 : 18;
  const muted = (recessive || variant === 'status' || variant === 'mediaSelect') && !hovered && !pressed && !open && !selected;
  const foreground = buttonForeground(theme, variant, tone, { selected, surface, muted });
  const checked = selected && !icon && variant !== 'mediaSelect' && variant !== 'navigation' && variant !== 'segment' && variant !== 'status' && variant !== 'capsule';
  const tip = tooltipContent(interaction.state, { name, tooltip, iconOnly, hint: props.accessibilityHint });
  const hint = useTooltip(target, tip.title, tip.detail, quotes);
  const handlers = chainHandlers(interaction.handlers, { onHoverIn, onHoverOut, onPressIn, onPressOut, onFocus, onBlur });
  return (<>
    <Pressable {...props} {...hint.handlers}
      {...(Platform.OS === 'web' && accessibilityRole === 'button' ? { 'aria-pressed': state.selected } : {})}
      ref={target} accessibilityRole={accessibilityRole} {...handlers}
      accessibilityLabel={read(Platform.OS === 'web' && accessibilityValue?.text ? text('control.valued', { name, value: accessibilityValue.text }) : name)}
      accessibilityHint={read(props.accessibilityHint)}
      accessibilityValue={Platform.OS === 'web' ? undefined : accessibilityValue && { text: read(accessibilityValue.text) }}
      accessibilityState={state}
      aria-busy={busy} aria-disabled={blocked}
      aria-checked={props['aria-checked'] ?? state.checked}
      aria-expanded={props['aria-expanded'] ?? state.expanded}
      aria-selected={Platform.OS === 'web' && accessibilityRole === 'button' ? undefined : props['aria-selected'] ?? state.selected}
      disabled={blocked}
      style={[styles.root(variant, size, tone, selected, iconOnly, touchLayout, surface, resolvedIconPosition),
        joined && styles.joined(joined), items && styles.outdent, styles.interaction(variant, tone, surface, iconOnly, selected, open, extendsHit(variant, size, touchLayout), hovered, pressed, focused, blocked)]}>
      {layersBackdrop(variant, size, tone, iconOnly, touchLayout) ? <BackdropLayer style={styles.backdrop(hovered || pressed || open)} /> : null}
      {checked && !items ? <Icon name="check" size={iconSize} color={foreground} /> : null}
      {leading}
      {icon && resolvedIconPosition === 'leading' ? variant === 'navigation'
        ? <View style={styles.wholeIcon}><Icon name={icon} size={iconSize} color={foreground} /></View>
        : <Icon name={icon} size={iconSize} color={foreground} /> : null}
      {row ? <>
        <View style={styles.rowCopy}>
          <Words writing={writing} quotes={quotes} numberOfLines={1} style={styles.rowTitle}>{label}</Words>
          {description ? <Words quotes={quotes} numberOfLines={1} style={styles.rowDetail}>{description}</Words> : null}
          {detail ? <Words writing={detailWriting} quotes={quotes} numberOfLines={1} style={styles.rowDetail}>{detail}</Words> : null}
        </View>
        {meta ? <Words quotes={quotes} numberOfLines={1} style={styles.rowMeta}>{meta}</Words> : null}
      </> : <>
        {items ? <><View style={styles.items}><BulletList writing={writing} quotes={quotes} items={items} color={foreground} selectable={false}
          variant={surface === 'media' ? 'inspectionBody' : 'action'} /></View>
          {checked ? <Icon name="check" size={iconSize} color={foreground} /> : null}</>
          : !iconOnly ? <Words writing={writing} quotes={quotes} numberOfLines={singleLine || variant === 'dictionary' || variant === 'select' || variant === 'mediaSelect' || variant === 'segment' ? 1 : undefined} style={[styles.label(variant, size, tone, selected, surface), (size === 'column' || variant === 'navigation') && styles.breaking, { color: foreground }]}>{busy ? text('control.busy', { action: label }) : label}</Words> : null}
        {detail ? <Words writing={detailWriting} quotes={quotes} numberOfLines={1} style={styles.detail(variant, surface)}>{detail}</Words> : null}
        {shortcut ? <Key label={shortcut} ink={foreground} /> : null}
      </>}
      {icon && resolvedIconPosition === 'trailing' ? <Icon name={icon} size={iconSize} color={foreground} /> : null}
    </Pressable>
    {hint.tooltip}
  </>);
});
