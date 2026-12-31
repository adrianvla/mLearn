import { useContext, useId, useLayoutEffect, useRef, useState, type ReactNode } from 'react';
import { Platform, TextInput, View, useWindowDimensions, type TextInputProps } from 'react-native';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import type {} from '@mlearn/theme/runtime';
import { useTexts } from '@mlearn/texts/react';
import type { Said } from '@mlearn/texts';
import { surface, surfaceInteraction } from './primitives/Surface';
import { compose, interactionFeedback } from './primitives/StylePart';
import { ControlGround } from './primitives/ControlGround';
import { Text } from './primitives/Text';
import { SettingRow } from './Layout';
import { TextFieldAccessory } from './TextFieldAccessory';
import { Icon } from './Icon';
import { useTooltip } from './primitives/Tooltip';
import { useInteractionState } from './primitives/InteractionState';
import { useShapes, type InWriting } from './primitives/Writing';
import { pointerLayout } from './primitives/PointerLayout';
import { useFormFactor } from './primitives/FormFactor';

type Props = Omit<TextInputProps, 'style' | 'accessibilityLabel' | 'accessibilityHint' | 'placeholder'> & {
  label: Said; placeholder?: Said; accessibilityHint?: Said; variant?: 'default' | 'search' | 'composer' | 'setting'; trailing?: ReactNode;
  multilineSize?: 'default' | 'compact';
  /** What is typed may be in this language. Left out: that of the screen. */
  writing?: InWriting;
  /** What to enter, shown on hovering the mark beside the label and read with the field. */
  help?: Said;
};

function Help({ text }: { readonly text: Said }) {
  const { theme } = useUnistyles();
  const target = useRef<View>(null);
  const hint = useTooltip(target, text);
  return <><View ref={target} {...hint.handlers} aria-hidden style={styles.help}>
    <Icon name="info" size={14} color={theme.colors.muted} /></View>{hint.tooltip}</>;
}

/** A setting that is typed: its row carries the name and what to enter, and the field sits where other settings have their control. */
export function SettingField({ help, ...props }: Omit<Props, 'variant' | 'multiline' | 'multilineSize' | 'trailing'>) {
  return <SettingRow label={props.label} description={help ? <Text variant="detail" muted>{help}</Text> : null}>
    <TextField {...props} variant="setting" accessibilityHint={props.accessibilityHint ?? help} />
  </SettingRow>;
}

export function TextField({ label, multiline = false, variant = 'default', multilineSize = 'default', trailing, help, writing = true, ...props }: Props) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const { named, font } = useShapes(writing);
  const media = useContext(ControlGround) === 'media';
  const window = useWindowDimensions();
  // A touch device is laid out as narrow for control heights, whatever its width.
  const width = useFormFactor() === 'desktop' ? window.width : Math.min(window.width, 719);
  const id = useId();
  const inputRef = useRef<TextInput>(null);
  const interaction = useInteractionState(props.editable === false);
  const { focused, hovered, pressed, disabled: blocked } = interaction.state;
  const look = styles.state(hovered, pressed, blocked, media);
  const [contentHeight, setContentHeight] = useState<number | null>(null);
  const compact = multiline && variant === 'default' && multilineSize === 'compact';
  const growing = variant === 'composer' || compact;
  const boxed = variant === 'default' || variant === 'setting';
  // A one-line compact field is exactly as tall as a single-line field beside it.
  const minimumHeight = compact ? pointerLayout(width < 720) ? theme.controls.height.regular : theme.controls.height.touch : 44;
  const maximumHeight = compact ? 200 : 120;
  useLayoutEffect(() => {
    const node = inputRef.current;
    if (!growing || Platform.OS !== 'web'
      || typeof HTMLElement === 'undefined' || !(node instanceof HTMLElement)) return;
    // Measure natural content, not the previously applied height. Otherwise a
    // cleared long value retains the old textarea height indefinitely.
    // Compact inputs own a 1 px border; the composer border is on its wrapper.
    const previous = node.style.height;
    node.style.height = compact ? '0px' : 'auto';
    const height = Math.min(maximumHeight, Math.max(minimumHeight, node.scrollHeight + (compact ? 2 : 0)));
    node.style.height = previous;
    setContentHeight(height);
  }, [growing, compact, minimumHeight, maximumHeight, props.value, width, theme.typography.body.fontSize, theme.typography.body.lineHeight]);
  const accessory = `${id}-keyboard`;
  const input = <TextInput {...props} placeholder={read(props.placeholder)} {...named} ref={inputRef} multiline={multiline}
    numberOfLines={props.numberOfLines ?? (variant === 'composer' ? 1 : undefined)}
    onContentSizeChange={growing && Platform.OS !== 'web' ? event => {
      setContentHeight(Math.min(maximumHeight, event.nativeEvent.contentSize.height + (compact ? 2 : 0)));
      props.onContentSizeChange?.(event);
    } : props.onContentSizeChange}
    onFocus={event => { interaction.handlers.onFocus(); props.onFocus?.(event); }}
    onBlur={event => { interaction.handlers.onBlur(); props.onBlur?.(event); }}
    inputAccessoryViewID={Platform.OS === 'ios' ? accessory : undefined}
    accessibilityLabel={read(label)} accessibilityLabelledBy={variant === 'default' ? id : undefined}
    accessibilityHint={read(props.accessibilityHint ?? help)}
    placeholderTextColor={media ? theme.media.muted : theme.colors.muted}
    style={[styles.input(multiline, variant === 'search', variant === 'composer', compact, contentHeight, width < 720, media),
      font(theme.typography.body), boxed && look, boxed && focused && styles.focus]} />;
  return <View style={[styles.field, variant === 'setting' && styles.setting]}
    onPointerEnter={event => { if (event.nativeEvent.pointerType !== 'touch') interaction.handlers.onHoverIn(); }}
    onPointerLeave={() => { interaction.handlers.onHoverOut(); interaction.handlers.onPressOut(); }}
    onPointerDown={interaction.handlers.onPressIn} onPointerUp={interaction.handlers.onPressOut}
    onPointerCancel={interaction.handlers.onPressOut}>
    {variant === 'search' ? <View style={[styles.search, look, focused && styles.focus]}><Icon name="search" size={18} color={theme.colors.muted} />{input}</View>
      : variant === 'composer' ? <View style={[styles.composer(media), look, focused && styles.focus]}>{input}
        {trailing ? <View style={styles.trailing}>{trailing}</View> : null}</View>
      : <>{variant === 'default' ? <View style={styles.label}><Text nativeID={id} variant="caption">{label}</Text>
        {help ? <Help text={help} /> : null}</View> : null}{input}</>}
    <TextFieldAccessory nativeID={accessory} />
  </View>;
}
const styles = StyleSheet.create((theme) => ({
  field: { gap: theme.spacing.small, minWidth: 0 },
  setting: { width: 200, maxWidth: '100%' },
  label: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.tiny },
  help: { padding: theme.spacing.tiny / 2, _web: { cursor: 'help' } },
  search: { flexDirection: 'row', alignItems: 'center', gap: theme.spacing.small, paddingHorizontal: theme.spacing.compact,
    ...surface(theme, 'control') },
  composer: (media: boolean) => ({ flexDirection: 'row', alignItems: 'flex-end', ...surface(theme, 'control', { media }) }),
  trailing: { padding: theme.spacing.tiny },
  // A field is already the lightest fill, so the control role's hover wash would not show; the tile role's also changes the outline.
  // Pressed sets the field in; disabled fades it. Focus keeps the field's own ring below.
  state: (hovered: boolean, pressed: boolean, disabled: boolean, media: boolean) => {
    const shown = { hovered, pressed, focused: false, disabled };
    return compose(surfaceInteraction(theme, shown, media ? { role: 'control', media } : { role: 'tile' }).style, interactionFeedback(theme, shown).style);
  },
  // The ring sits on whichever element draws the field's border.
  focus: { _web: { outlineWidth: 2, outlineStyle: 'solid', outlineColor: theme.colors.accent, outlineOffset: 0 } },
  input: (multiline: boolean, search: boolean, composer: boolean, compact: boolean, height: number | null, touchLayout: boolean, media: boolean) => {
    // Fields share the control height on pointer layouts; touch keeps the 44 pt target.
    const control = pointerLayout(touchLayout) ? theme.controls.height.regular : theme.controls.height.touch;
    const fieldPadding = Math.max(theme.spacing.tiny / 2, (control - theme.typography.body.lineHeight - 2) / 2);
    return { ...theme.typography[search ? 'caption' : 'body'], minWidth: 0, flex: search || composer ? 1 : undefined,
    minHeight: multiline && !composer ? compact ? control : 180 : composer ? 44 : control,
    maxHeight: composer ? 120 : compact ? 200 : undefined, height: (composer || compact) && height !== null ? Math.min(compact ? 200 : 120, height) : undefined,
    ...(search || composer ? { borderWidth: 0, backgroundColor: 'transparent' } : surface(theme, 'control', { media })),
    color: media ? theme.media.text : theme.colors.text,
    paddingVertical: search ? theme.spacing.small : composer || multiline && !compact ? theme.spacing.compact : fieldPadding,
    paddingHorizontal: search ? 0 : theme.spacing.compact,
    textAlignVertical: multiline ? 'top' : 'center',
    // The field's themed ring is the only focus indicator, on whichever element draws the field's border.
    _web: { ...theme.typography[search ? 'caption' : 'body']._web, outlineStyle: 'none',
      ...(search ? { minHeight: touchLayout ? theme.controls.height.touch : theme.controls.height.compact, paddingVertical: theme.spacing.tiny } : {}) } };
  },
}));
