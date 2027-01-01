import { forwardRef, useCallback, useContext, useEffect, useRef } from 'react';
import { Platform, ScrollView, View, useWindowDimensions } from 'react-native';
import { useSafeAreaInsets } from 'react-native-safe-area-context';
import * as Primitive from '@rn-primitives/dropdown-menu';
import { StyleSheet, useUnistyles } from 'react-native-unistyles';
import { useTexts } from '@mlearn/texts/react';
import { text, type Said } from '@mlearn/texts';
import { Button } from './Button';
import type { IconName } from './Icon';
import { DialogPortalContext } from './Dialog';
import { GroundContext, useGround } from './primitives/Ground';
import { inlineSurface, surface } from './primitives/Surface';
import { WritingScope } from './primitives/Writing';

type Action = {
  readonly id: string;
  readonly label: Said;
  readonly onPress: () => void;
  readonly disabled?: boolean;
  readonly current?: boolean;
};

/** One action per opening, with platform-owned positioning and keyboard focus. */
export const Menu = forwardRef<View, {
  readonly label: Said;
  readonly icon: IconName;
  readonly actions: readonly Action[];
  readonly disabled?: boolean;
  /** `mediaSelect`: a quiet trigger on a media panel, with no fill until hovered or pressed. */
  readonly variant?: 'media' | 'mediaSelect' | 'quiet' | 'capsule';
  /** Muted until hovered; a menu that holds the only route to common actions turns this off. */
  readonly recessive?: boolean;
  /** Something the menu opened is showing. */
  readonly selected?: boolean;
}>(function Menu({ label, icon, actions, disabled = false, variant = 'media', recessive = variant === 'media', selected }, ref) {
  const read = useTexts();
  const { theme } = useUnistyles();
  const { width, height } = useWindowDimensions();
  const safeArea = useSafeAreaInsets();
  const portal = useContext(DialogPortalContext);
  const writing = useContext(WritingScope);
  const chosen = useRef(false);
  const queued = useRef<Action | null>(null);
  const trigger = useRef<Primitive.TriggerRef | null>(null);
  const isOpen = useRef(false);
  const blocked = disabled || actions.length === 0;
  // The popper keeps content inside these insets; the content may use all the height between them.
  const insets = { top: safeArea.top + 12, right: safeArea.right + 12, bottom: safeArea.bottom + 12, left: safeArea.left + 12 };
  const web = Platform.OS === 'web';
  // A menu of a control over media opens over the same media, so it is dark in both themes.
  const around = useGround();
  const ground = variant === 'media' || variant === 'mediaSelect' ? 'media' : variant === 'capsule' ? 'content' : around;
  const triggerRef = useCallback((node: Primitive.TriggerRef | null) => {
    trigger.current = node;
    if (typeof ref === 'function') ref(node);
    else if (ref) ref.current = node;
  }, [ref]);
  useEffect(() => () => { queued.current = null; }, []);
  const publishChoice = useCallback((event: Event) => {
    const action = queued.current;
    queued.current = null;
    if (!action) return;
    // Opening a drawer before the menu restores focus makes the menu and
    // drawer focus scopes compete, dismissing the newly opened compact pane.
    event.preventDefault();
    trigger.current?.focus();
    action.onPress();
  }, []);
  return <Primitive.Root onOpenChange={open => {
    isOpen.current = open;
    if (open) chosen.current = false;
  }}>
    <Primitive.Trigger ref={triggerRef} asChild disabled={blocked}>
      <Button label={label} icon={icon} iconOnly variant={variant} recessive={recessive} size="compact" disabled={blocked}
        accessibilityState={selected === undefined ? undefined : { selected }}
        // Use the same click path for pointer and AT activation on web.
        // Suppress Radix's pointer-down toggle, not its menu keyboard handling.
        onPointerDown={web ? event => { if (event.nativeEvent.button === 0) event.preventDefault(); } : undefined}
        onPress={web ? event => {
          if (blocked || (event.nativeEvent instanceof MouseEvent && event.nativeEvent.ctrlKey)) return;
          if (isOpen.current) trigger.current?.close();
          else trigger.current?.open();
        } : undefined} />
    </Primitive.Trigger>
    <Primitive.Portal container={portal ?? undefined}>
      <Primitive.Overlay style={styles.overlay}>
        <Primitive.Content asChild side="top" align="end" sideOffset={4}
          {...(Platform.OS === 'web' ? { onCloseAutoFocus: publishChoice } : {})}
          insets={insets}>
          <View testID="menu-surface" style={[styles.content(ground), inlineSurface(theme, 'raised', { media: ground === 'media' }), {
            maxWidth: width - insets.left - insets.right, maxHeight: height - insets.top - insets.bottom }]}>
            <WritingScope.Provider value={writing}><GroundContext.Provider value={ground}><ScrollView style={styles.scroll} contentContainerStyle={styles.actions} keyboardShouldPersistTaps="handled">
              {actions.map(action => <Primitive.Item key={action.id} asChild textValue={read(action.label)}
                disabled={action.disabled} onPress={() => {
                  if (chosen.current) return;
                  chosen.current = true;
                  if (Platform.OS === 'web') queued.current = action;
                  else action.onPress();
                }}>
                <Button testID={`menu-action-${action.id}`} label={action.label} accessibilityLabel={action.current ? text('menu.current', { action: action.label }) : action.label}
                  accessibilityRole="menuitem" icon={action.current ? 'check' : undefined}
                  variant="option" size="compact" disabled={action.disabled} />
              </Primitive.Item>)}
            </ScrollView></GroundContext.Provider></WritingScope.Provider>
          </View>
        </Primitive.Content>
      </Primitive.Overlay>
    </Primitive.Portal>
  </Primitive.Root>;
});
const styles = StyleSheet.create(theme => ({
  overlay: { position: 'absolute', top: 0, left: 0, right: 0, bottom: 0,
    // Native actions must win hit testing over absolute source chrome too.
    zIndex: 1100, _web: { position: 'fixed' } },
  content: (ground: 'content' | 'media') => ({ minWidth: 180, ...surface(theme, 'raised', { media: ground === 'media' }) }),
  scroll: { flexShrink: 1 },
  actions: { padding: theme.spacing.tiny, gap: theme.spacing.tiny },
}));
