import { Platform, ScrollView, View, useWindowDimensions } from 'react-native';
import { useContext, useState } from 'react';
import * as Primitive from '@rn-primitives/select';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import { text, type Said } from '@mlearn/texts';
import { Icon } from './Icon';
import { Button } from './Button';
import { Text, type Learned } from './primitives/Text';
import { DialogPortalContext } from './Dialog';
import { inlineSurface, shape, surface, surfaceState } from './primitives/Surface';
import { GroundContext, useGround } from './primitives/Ground';
import { useInteractionState } from './primitives/InteractionState';
import { WritingScope } from './primitives/Writing';
import { useFormFactor } from './primitives/FormFactor';
import { pointerLayout } from './primitives/PointerLayout';

type Option = Learned & { readonly value: string; readonly label: Said; readonly testID?: string };

/** One option: the list moves focus to the option under the pointer or the arrow keys, and that option
 * shows the control role's hover surface in place of the browser's own outline. */
function SelectItem({ option, chosen, media }: { readonly option: Option; readonly chosen: boolean; readonly media: boolean }) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const interaction = useInteractionState();
  const dense = pointerLayout(useFormFactor() !== 'desktop');
  // Radix moves focus to the option under the pointer or the arrow keys, so focus marks the highlighted option.
  // The option element is Radix's own DOM node: only DOM events and a plain inline style reach it. A zero-width
  // solid outline replaces the browser's `auto` ring, which ignores its width.
  return <Primitive.Item value={option.value} label={read(option.label)} aria-label={read(option.label)}
    onFocus={interaction.handlers.onHoverIn} onBlur={interaction.handlers.onHoverOut} style={{ outlineStyle: 'solid', outlineWidth: 0 }}>
    <View testID={option.testID} style={[styles.item(dense), chosen && styles.selected(media), interaction.state.hovered && !chosen && styles.highlighted(media)]}>
      <Text writing={option.writing} quotes={option.quotes} variant="caption" tone={media ? 'media' : undefined}>{option.label}</Text>
      <Primitive.ItemIndicator><View style={styles.indicator}>
        <Icon name="check" size={16} color={media ? theme.media.text : theme.colors.text} />
      </View></Primitive.ItemIndicator>
    </View>
  </Primitive.Item>;
}

/** A labelled, keyboard/touch accessible selection with one portable owner. */
export function Select({ label, value, options, onValueChange, disabled = false, placeholder = text('control.choose'), variant = 'default',
  size = 'default', testID }: {
  readonly label: Said;
  readonly value: string;
  readonly options: readonly Option[];
  readonly onValueChange: (value: string) => void;
  readonly disabled?: boolean;
  readonly placeholder?: Said;
  readonly variant?: 'default' | 'media' | 'status';
  readonly size?: 'default' | 'compact';
  readonly testID?: string;
}) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const portal = useContext(DialogPortalContext);
  const writing = useContext(WritingScope);
  const { height, width } = useWindowDimensions();
  const [open, setOpen] = useState(false);
  const selected = options.find(option => option.value === value);
  // The list of a control over media opens over the same media, so it is dark in both themes.
  const ground = useGround();
  const media = variant === 'media' || variant === 'default' && ground === 'media';
  const items = options.map(option => <SelectItem key={option.value} option={option} chosen={option.value === value} media={media} />);
  return <Primitive.Root value={selected && { value: selected.value, label: read(selected.label) }} onOpenChange={setOpen} onValueChange={option => {
    if (option) onValueChange(option.value);
  }}>
    <Primitive.Trigger asChild disabled={disabled || !options.length}>
      <Button testID={testID} writing={selected?.writing} quotes={selected?.quotes} label={selected?.label ?? placeholder} accessibilityLabel={label}
        role="combobox" accessibilityRole="combobox"
        accessibilityValue={{ text: selected?.label ?? placeholder }} accessibilityState={{ expanded: open }}
        variant={media ? 'mediaSelect' : variant === 'status' ? 'status' : 'select'} size={media ? 'compact' : size}
        icon="chevronDown" iconPosition="trailing"
        disabled={disabled || !options.length} />
    </Primitive.Trigger>
    {/* Web Select positions its content outside Overlay. Keep that portal in
        the owning dialog's stacking/focus scope rather than behind its body. */}
    <Primitive.Portal container={portal ?? undefined}>
      <Primitive.Overlay style={styles.overlay}>
        <Primitive.Content sideOffset={4} asChild>
          <View testID="select-surface" style={[styles.content(media), inlineSurface(theme, 'raised', { media }), {
          maxHeight: Math.min(320, height - 40), maxWidth: width - 24,
        }]}>
          <WritingScope.Provider value={writing}><GroundContext.Provider value={media ? 'media' : 'content'}>{Platform.OS === 'web' ? <Primitive.Viewport>{items}</Primitive.Viewport>
            : <ScrollView style={{ maxHeight: Math.min(310, height - 50) }}
                keyboardShouldPersistTaps="handled">{items}</ScrollView>}</GroundContext.Provider></WritingScope.Provider>
          </View>
        </Primitive.Content>
      </Primitive.Overlay>
    </Primitive.Portal>
  </Primitive.Root>;
}

const styles = StyleSheet.create(theme => ({
  overlay: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    ...(Platform.OS === 'web' ? { _web: { position: 'fixed', zIndex: 1100 } } : {}) },
  content: (media: boolean) => ({ ...surface(theme, 'raised', { media }), padding: theme.spacing.tiny, minWidth: media ? 120 : 180 }),
  item: (dense: boolean) => ({ minHeight: dense ? 32 : 44, flexDirection: 'row', alignItems: 'center', gap: theme.spacing.medium,
    justifyContent: 'space-between', paddingHorizontal: theme.spacing.compact,
    paddingVertical: dense ? theme.spacing.tiny : theme.spacing.small, ...shape(theme, 'popover'),
    _web: { cursor: 'pointer' } }),
  selected: (media: boolean) => ({ ...surface(theme, 'control', { state: 'selected', outline: false, media }), ...shape(theme, 'popover') }),
  highlighted: (media: boolean) => ({ ...surfaceState(theme, 'control', 'hover', media), ...shape(theme, 'popover') }),
  indicator: { width: 16, height: 16 },
}));
