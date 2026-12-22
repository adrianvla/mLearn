import { Platform, ScrollView, View, useWindowDimensions } from 'react-native';
import { useContext, useState } from 'react';
import * as Primitive from '@rn-primitives/select';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { Icon } from './Icon';
import { Button } from './Button';
import { Text } from './primitives/Text';
import { DialogPortalContext } from './Dialog';
import { inlineSurface, shape, surface, surfaceState } from './primitives/Surface';
import { useInteractionState } from './primitives/InteractionState';
import { chainHandlers } from './primitives/Capability';

type Option = { readonly value: string; readonly label: string; readonly testID?: string };

/** One option: the list moves focus to the option under the pointer or the arrow keys, and that option
 * shows the control role's hover surface in place of the browser's own outline. */
function SelectItem({ option, chosen }: { readonly option: Option; readonly chosen: boolean }) {
  const { theme } = useUnistyles();
  const interaction = useInteractionState();
  const { hovered, focused } = interaction.state;
  // Radix moves focus by script for the pointer too, so any focus here marks the highlighted option.
  const handlers = chainHandlers(interaction.handlers, { onFocus: () => interaction.handlers.onHoverIn(), onBlur: () => interaction.handlers.onHoverOut() });
  return <Primitive.Item value={option.value} label={option.label} aria-label={option.label} {...handlers} style={styles.itemFrame}>
    <View testID={option.testID} style={[styles.item, chosen && styles.selected, (hovered || focused) && !chosen && styles.highlighted]}>
      <Text variant="caption">{option.label}</Text>
      <Primitive.ItemIndicator><View style={styles.indicator}>
        <Icon name="check" size={16} color={theme.colors.text} />
      </View></Primitive.ItemIndicator>
    </View>
  </Primitive.Item>;
}

/** A labelled, keyboard/touch accessible selection with one portable owner. */
export function Select({ label, value, options, onValueChange, disabled = false, placeholder = 'Select', variant = 'default',
  size = 'default', testID }: {
  readonly label: string;
  readonly value: string;
  readonly options: readonly Option[];
  readonly onValueChange: (value: string) => void;
  readonly disabled?: boolean;
  readonly placeholder?: string;
  readonly variant?: 'default' | 'media' | 'status';
  readonly size?: 'default' | 'compact';
  readonly testID?: string;
}) {
  const { theme } = useUnistyles();
  const portal = useContext(DialogPortalContext);
  const { height, width } = useWindowDimensions();
  const [open, setOpen] = useState(false);
  const selected = options.find(option => option.value === value);
  const items = options.map(option => <SelectItem key={option.value} option={option} chosen={option.value === value} />);
  return <Primitive.Root value={selected} onOpenChange={setOpen} onValueChange={option => {
    if (option) onValueChange(option.value);
  }}>
    <Primitive.Trigger asChild disabled={disabled || !options.length}>
      <Button testID={testID} label={selected?.label ?? placeholder} accessibilityLabel={label}
        role="combobox" accessibilityRole="combobox"
        accessibilityValue={{ text: selected?.label ?? placeholder }} accessibilityState={{ expanded: open }}
        variant={variant === 'media' ? 'mediaSelect' : variant === 'status' ? 'status' : 'select'} size={variant === 'media' ? 'compact' : size}
        icon="chevronDown" iconPosition="trailing"
        disabled={disabled || !options.length} />
    </Primitive.Trigger>
    {/* Web Select positions its content outside Overlay. Keep that portal in
        the owning dialog's stacking/focus scope rather than behind its body. */}
    <Primitive.Portal container={portal ?? undefined}>
      <Primitive.Overlay style={styles.overlay}>
        <Primitive.Content sideOffset={4} asChild>
          <View style={[styles.content, inlineSurface(theme, 'raised'), {
          maxHeight: Math.min(320, height - 40), maxWidth: width - 24,
        }]}>
          {Platform.OS === 'web' ? <Primitive.Viewport>{items}</Primitive.Viewport>
            : <ScrollView style={{ maxHeight: Math.min(310, height - 50) }}
                keyboardShouldPersistTaps="handled">{items}</ScrollView>}
          </View>
        </Primitive.Content>
      </Primitive.Overlay>
    </Primitive.Portal>
  </Primitive.Root>;
}

const styles = StyleSheet.create(theme => ({
  overlay: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    ...(Platform.OS === 'web' ? { _web: { position: 'fixed', zIndex: 1100 } } : {}) },
  content: { ...surface(theme, 'raised'), padding: theme.spacing.tiny, minWidth: 180 },
  item: { minHeight: 44, flexDirection: 'row', alignItems: 'center', gap: theme.spacing.medium,
    justifyContent: 'space-between', paddingHorizontal: theme.spacing.compact,
    paddingVertical: theme.spacing.small, ...shape(theme, 'popover'),
    _web: { minHeight: 32, paddingVertical: theme.spacing.tiny, cursor: 'pointer' } },
  selected: { ...surface(theme, 'control', { state: 'selected', outline: false }), ...shape(theme, 'popover') },
  highlighted: { ...surfaceState(theme, 'control', 'hover'), ...shape(theme, 'popover') },
  itemFrame: { _web: { outlineStyle: 'none' } },
  indicator: { width: 16, height: 16 },
}));
