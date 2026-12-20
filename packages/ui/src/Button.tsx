import { forwardRef, useImperativeHandle, useRef } from 'react';
import { Platform, Pressable, Text, View, useWindowDimensions, type PressableProps } from 'react-native';
import { useUnistyles } from 'react-native-unistyles';
import styles, { buttonForeground, type ButtonVariant, type ButtonTone, type ButtonSize, type ButtonSurface } from './Button.styles';
import { Icon, type IconName } from './Icon';
import { Key } from './Key';
import { useTooltip } from './primitives/Tooltip';
import { useInteractionState } from './primitives/InteractionState';
import { useFormFactor } from './primitives/FormFactor';

export type ButtonProps = Omit<PressableProps, 'children' | 'style'> & {
  label: string;
  detail?: string;
  /** Keyboard key that triggers this action, shown as a keycap. */
  shortcut?: string;
  description?: string;
  meta?: string;
  busy?: boolean;
  size?: ButtonSize;
  variant?: ButtonVariant;
  tone?: ButtonTone;
  surface?: ButtonSurface;
  icon?: IconName;
  iconOnly?: boolean;
  iconPosition?: 'leading' | 'trailing';
  /** Hover hint. Icon-only buttons show their name without one. */
  tooltip?: string;
  /** Position inside a row of buttons that share one outline. */
  joined?: 'start' | 'middle' | 'end';
  /** Secondary chrome: muted until the pointer reaches it. */
  recessive?: boolean;
};

export const Button = forwardRef<View, ButtonProps>(function Button({ label, detail, shortcut, description, meta, busy = false, disabled = false, variant = 'primary', size = 'default', tone = 'neutral', surface = 'content', icon, iconOnly = false, iconPosition, tooltip, joined, recessive = false, accessibilityValue, accessibilityRole = 'button', onHoverIn, onHoverOut, onPressIn, onPressOut, onFocus, onBlur, ...props }, ref) {
  const { theme } = useUnistyles();
  const target = useRef<View>(null);
  useImperativeHandle(ref, () => target.current as View);
  // A touch device keeps the 44 px target at any width; only a pointer window gets the denser controls.
  const narrow = useWindowDimensions().width < 720;
  const touchLayout = useFormFactor() !== 'desktop' || narrow;
  const interaction = useInteractionState(disabled || busy);
  const { hovered, pressed, focused, disabled: blocked } = interaction.state;
  const state = { ...props.accessibilityState, disabled: blocked, busy };
  const resolvedIconPosition = iconPosition ?? (variant === 'disclosure'
    || (icon === 'chevronRight' || icon === 'chevronDown') && state.expanded !== undefined ? 'trailing' : 'leading');
  const selected = state.selected === true;
  const row = variant === 'navigation' && size === 'row';
  const name = props.accessibilityLabel ?? label;
  const iconSize = row ? 40 : variant === 'mediaSync' || variant === 'mediaClose' ? 20 : variant === 'select' || variant === 'mediaSelect' || variant === 'status' ? 14 : size === 'default' && variant !== 'navigation' || variant === 'capsule' ? 20 : 18;
  const muted = (recessive || variant === 'status' || variant === 'mediaSelect') && !hovered;
  const foreground = muted ? variant === 'status' ? theme.colors.muted : theme.media.muted
    : buttonForeground(theme, variant, tone, selected, surface);
  const checked = selected && !icon && variant !== 'navigation' && variant !== 'segment' && variant !== 'status' && variant !== 'capsule';
  const hint = useTooltip(target, tooltip ?? (iconOnly || blocked && props.accessibilityHint ? name : undefined),
    blocked ? props.accessibilityHint : undefined);
  return (<>
    <Pressable {...props} {...hint.handlers}
      {...(Platform.OS === 'web' && accessibilityRole === 'button' ? { 'aria-pressed': state.selected } : {})}
      ref={target} accessibilityRole={accessibilityRole}
      onHoverIn={event => { interaction.handlers.onHoverIn(); onHoverIn?.(event); }}
      onHoverOut={event => { interaction.handlers.onHoverOut(); onHoverOut?.(event); }}
      onPressIn={event => { interaction.handlers.onPressIn(); onPressIn?.(event); }}
      onPressOut={event => { interaction.handlers.onPressOut(); onPressOut?.(event); }}
      onFocus={event => { interaction.handlers.onFocus(); onFocus?.(event); }}
      onBlur={event => { interaction.handlers.onBlur(); onBlur?.(event); }}
      accessibilityLabel={Platform.OS === 'web' && accessibilityValue?.text ? `${name}: ${accessibilityValue.text}` : name}
      accessibilityValue={Platform.OS === 'web' ? undefined : accessibilityValue}
      accessibilityState={state}
      aria-busy={busy} aria-disabled={blocked}
      aria-checked={props['aria-checked'] ?? state.checked}
      aria-expanded={props['aria-expanded'] ?? state.expanded}
      aria-selected={Platform.OS === 'web' && accessibilityRole === 'button' ? undefined : props['aria-selected'] ?? state.selected}
      disabled={blocked}
      style={[styles.root(variant, size, tone, selected, iconOnly, touchLayout, surface, resolvedIconPosition),
        joined && styles.joined(joined), hovered && !blocked && styles.hover(variant, tone, surface), pressed && styles.pressed, focused && !blocked && styles.focus, blocked && styles.disabled]}>
      {checked ? <Icon name="check" size={iconSize} color={foreground} /> : null}
      {icon && resolvedIconPosition === 'leading' ? <Icon name={icon} size={iconSize} color={foreground} /> : null}
      {row ? <View style={styles.rowCopy}>
        <View style={styles.rowHeading}><Text numberOfLines={1} style={styles.rowTitle}>{label}</Text>
          {meta ? <Text numberOfLines={1} style={styles.rowMeta}>{meta}</Text> : null}</View>
        {description ? <Text numberOfLines={1} style={styles.rowDetail}>{description}</Text> : null}
        {detail ? <Text numberOfLines={1} style={styles.rowDetail}>{detail}</Text> : null}
      </View> : <>
        {!iconOnly ? <Text numberOfLines={variant === 'dictionary' || variant === 'select' || variant === 'mediaSelect' ? 1 : undefined} style={[styles.label(variant, size, tone, selected, surface), { color: foreground }]}>{busy ? `${label}…` : label}</Text> : null}
        {detail ? <Text numberOfLines={1} style={styles.detail}>{detail}</Text> : null}
        {shortcut ? <Key label={shortcut} /> : null}
      </>}
      {icon && resolvedIconPosition === 'trailing' ? <Icon name={icon} size={iconSize} color={foreground} /> : null}
    </Pressable>
    {hint.tooltip}
  </>);
});
