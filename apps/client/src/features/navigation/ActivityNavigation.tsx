import type { ReactNode } from 'react';
import { useRouter } from 'expo-router';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Menu } from '@mlearn/ui/menu';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { nativeTabBar } from '../../bootstrap/tabBar';

type Destination = 'plan' | 'knowledge' | 'material' | 'review';
type Back = { readonly label: string; readonly onPress: () => void; readonly disabled?: boolean };
type Place = { readonly active: Destination; readonly packageId?: string; readonly back?: Back };

export function ActivityBackButton({ label, onPress, disabled }: Back) {
  return <Button label={label} icon="arrowLeft" iconOnly variant="quiet" size="compact"
    disabled={disabled} onPress={onPress} />;
}

/** Where each destination leads from here. Review is a pushed activity, so leaving it dismisses back. */
function useDestinations(active: Destination, packageId?: string) {
  const router = useRouter();
  const scoped = packageId ? { packageId } : {};
  const collection = (pathname: '/plan' | '/knowledge') => () => {
    const destination = { pathname, params: scoped };
    if (active === 'review') router.dismissTo(destination);
    else router.navigate(destination);
  };
  return {
    home: () => active === 'review' ? router.dismissTo('/') : router.navigate('/'),
    plan: collection('/plan'),
    knowledge: collection('/knowledge'),
    material: () => active === 'review' ? router.dismissTo('/materials') : router.navigate('/materials'),
    review: () => router.push({ pathname: '/review', params: scoped }),
    conversation: () => router.push('/messenger'),
    settings: () => router.push('/settings'),
  };
}

/** Collection peers stay in context; other activities remain available without a global rail.
 * On a touch device the header keeps only the screen's own title: the way back and the peers
 * are in the screen's `ActivityCapsule`.
 */
export function ActivityNavigation({ active, packageId, back, children }: Place & { readonly children: ReactNode }) {
  const go = useDestinations(active, packageId);
  const compact = useWindowDimensions().width < 700;
  const touch = useFormFactor() !== 'desktop';
  if (touch) return <View style={styles.navigation}>{children}</View>;
  // Review sits above the tabs, so only the tabbed management views hand peers to the native bar.
  const tabbed = nativeTabBar && active !== 'review';
  return <View style={styles.navigation}>
    {back ? <ActivityBackButton {...back} />
      : tabbed ? null : <ActivityBackButton label="Home" onPress={go.home} />}
    {children}
    {!tabbed && !compact && active !== 'review' ? <View style={styles.collections}>
      <SegmentedControl value={active} options={[
        { value: 'plan', label: 'Plan' }, { value: 'knowledge', label: 'Knowledge' }, { value: 'material', label: 'Material' },
      ]} onValueChange={value => {
        if (value === 'plan') go.plan();
        else if (value === 'knowledge') go.knowledge();
        else if (value === 'material') go.material();
      }} />
    </View> : null}
    <Menu label="More destinations" icon="more" variant="quiet" actions={[
      ...(back ? [{ id: 'home', label: 'Home', onPress: go.home }] : []),
      ...(!tabbed && (compact || active === 'review') ? [
        { id: 'plan', label: 'Plan', current: active === 'plan', onPress: go.plan },
        { id: 'knowledge', label: 'Knowledge', current: active === 'knowledge', onPress: go.knowledge },
        { id: 'material', label: 'Material', current: active === 'material', onPress: go.material },
      ] : []),
      ...(active !== 'review' ? [{ id: 'review', label: 'Review', onPress: go.review }] : []),
      { id: 'conversation', label: 'Conversation', onPress: go.conversation },
      { id: 'settings', label: 'Settings', onPress: go.settings },
    ]} />
  </View>;
}

/** Touch layouts: the way back and the collection peers at the thumb, as the screen's capsule. */
export function ActivityCapsule({ active, packageId, back }: Place) {
  const go = useDestinations(active, packageId);
  // The platform tab bar already carries Home and the collection peers.
  if (nativeTabBar && active !== 'review') return null;
  return <ControlCapsule label="Destinations">
    <Button label={back?.label ?? 'Home'} icon={back ? 'arrowLeft' : 'home'} iconOnly variant="capsule" size="compact"
      disabled={back?.disabled} onPress={back?.onPress ?? go.home} />
    <CapsuleDivider />
    <Button label="Plan" variant="capsule" size="compact" accessibilityState={{ selected: active === 'plan' }} onPress={go.plan} />
    <Button label="Knowledge" variant="capsule" size="compact" accessibilityState={{ selected: active === 'knowledge' }} onPress={go.knowledge} />
    <Button label="Material" variant="capsule" size="compact" accessibilityState={{ selected: active === 'material' }} onPress={go.material} />
    <Menu label="More destinations" icon="more" variant="capsule" actions={[
      ...(back ? [{ id: 'home', label: 'Home', onPress: go.home }] : []),
      ...(active !== 'review' ? [{ id: 'review', label: 'Review', onPress: go.review }] : []),
      { id: 'conversation', label: 'Conversation', onPress: go.conversation },
      { id: 'settings', label: 'Settings', onPress: go.settings },
    ]} />
  </ControlCapsule>;
}

const styles = StyleSheet.create(theme => ({
  navigation: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
    gap: theme.spacing.small, minWidth: 0, maxWidth: '100%' },
  collections: { width: 280, minWidth: 0 },
}));
