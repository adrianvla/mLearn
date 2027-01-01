import type { ReactNode } from 'react';
import { useRouter } from 'expo-router';
import { View, useWindowDimensions } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import { Button } from '@mlearn/ui/button';
import { CapsuleDivider, ControlCapsule } from '@mlearn/ui/control-capsule';
import { useFormFactor } from '@mlearn/ui/form-factor';
import { Menu } from '@mlearn/ui/menu';
import type { PageHeaderProps } from '@mlearn/ui/layout';
import { SegmentedControl } from '@mlearn/ui/segmented-control';
import { text, type Said } from '@mlearn/texts';
import { nativeTabBar } from '../../bootstrap/tabBar';

type Destination = 'plan' | 'knowledge' | 'material' | 'review';
type Back = { readonly label: Said; readonly onPress: () => void; readonly disabled?: boolean };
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
export function useActivityHeader({ active, packageId, back }: Place): Pick<PageHeaderProps, 'back' | 'beside'> {
  const go = useDestinations(active, packageId);
  const compact = useWindowDimensions().width < 700;
  const touch = useFormFactor() !== 'desktop';
  if (touch) return {};
  // Review sits above the tabs, so only the tabbed management views hand peers to the native bar.
  const tabbed = nativeTabBar && active !== 'review';
  const home = tabbed ? undefined : { label: text('place.home'), onPress: go.home };
  const way = back ?? home;
  return { ...(way ? { back: way } : {}), beside: <>
    {!tabbed && !compact && active !== 'review' ? <View style={styles.collections}>
      <SegmentedControl value={active} options={[
        { value: 'plan', label: text('place.plan') }, { value: 'knowledge', label: text('place.knowledge') }, { value: 'material', label: text('place.material') },
      ]} onValueChange={value => {
        if (value === 'plan') go.plan();
        else if (value === 'knowledge') go.knowledge();
        else if (value === 'material') go.material();
      }} />
    </View> : null}
    <Menu label={text('place.more')} icon="more" variant="quiet" actions={[
      ...(back ? [{ id: 'home', label: text('place.home'), onPress: go.home }] : []),
      ...(!tabbed && (compact || active === 'review') ? [
        { id: 'plan', label: text('place.plan'), current: active === 'plan', onPress: go.plan },
        { id: 'knowledge', label: text('place.knowledge'), current: active === 'knowledge', onPress: go.knowledge },
        { id: 'material', label: text('place.material'), current: active === 'material', onPress: go.material },
      ] : []),
      ...(active !== 'review' ? [{ id: 'review', label: text('place.review'), onPress: go.review }] : []),
      { id: 'conversation', label: text('place.conversation'), onPress: go.conversation },
      { id: 'settings', label: text('place.settings'), onPress: go.settings },
    ]} />
  </> };
}

/** The header as Review still draws it. */
export function ActivityNavigation({ active, packageId, back, children }: Place & { readonly children: ReactNode }) {
  const go = useDestinations(active, packageId);
  const compact = useWindowDimensions().width < 700;
  const touch = useFormFactor() !== 'desktop';
  if (touch) return <View style={styles.navigation}>{children}</View>;
  // Review sits above the tabs, so only the tabbed management views hand peers to the native bar.
  const tabbed = nativeTabBar && active !== 'review';
  return <View style={styles.navigation}>
    {back ? <ActivityBackButton {...back} />
      : tabbed ? null : <ActivityBackButton label={text('place.home')} onPress={go.home} />}
    {children}
    {!tabbed && !compact && active !== 'review' ? <View style={styles.collections}>
      <SegmentedControl value={active} options={[
        { value: 'plan', label: text('place.plan') }, { value: 'knowledge', label: text('place.knowledge') }, { value: 'material', label: text('place.material') },
      ]} onValueChange={value => {
        if (value === 'plan') go.plan();
        else if (value === 'knowledge') go.knowledge();
        else if (value === 'material') go.material();
      }} />
    </View> : null}
    <Menu label={text('place.more')} icon="more" variant="quiet" actions={[
      ...(back ? [{ id: 'home', label: text('place.home'), onPress: go.home }] : []),
      ...(!tabbed && (compact || active === 'review') ? [
        { id: 'plan', label: text('place.plan'), current: active === 'plan', onPress: go.plan },
        { id: 'knowledge', label: text('place.knowledge'), current: active === 'knowledge', onPress: go.knowledge },
        { id: 'material', label: text('place.material'), current: active === 'material', onPress: go.material },
      ] : []),
      ...(active !== 'review' ? [{ id: 'review', label: text('place.review'), onPress: go.review }] : []),
      { id: 'conversation', label: text('place.conversation'), onPress: go.conversation },
      { id: 'settings', label: text('place.settings'), onPress: go.settings },
    ]} />
  </View>;
}

/** Touch layouts: the way back and the collection peers at the thumb, as the screen's capsule. */
export function ActivityCapsule({ active, packageId, back }: Place) {
  const go = useDestinations(active, packageId);
  // The platform tab bar already carries Home and the collection peers.
  if (nativeTabBar && active !== 'review') return null;
  return <ControlCapsule label={text('place.all')}>
    <Button label={back?.label ?? text('place.home')} icon={back ? 'arrowLeft' : 'home'} iconOnly variant="capsule" size="compact"
      disabled={back?.disabled} onPress={back?.onPress ?? go.home} />
    <CapsuleDivider />
    <Button label={text('place.plan')} variant="capsule" size="compact" accessibilityState={{ selected: active === 'plan' }} onPress={go.plan} />
    <Button label={text('place.knowledge')} variant="capsule" size="compact" accessibilityState={{ selected: active === 'knowledge' }} onPress={go.knowledge} />
    <Button label={text('place.material')} variant="capsule" size="compact" accessibilityState={{ selected: active === 'material' }} onPress={go.material} />
    <Menu label={text('place.more')} icon="more" variant="capsule" actions={[
      ...(back ? [{ id: 'home', label: text('place.home'), onPress: go.home }] : []),
      ...(active !== 'review' ? [{ id: 'review', label: text('place.review'), onPress: go.review }] : []),
      { id: 'conversation', label: text('place.conversation'), onPress: go.conversation },
      { id: 'settings', label: text('place.settings'), onPress: go.settings },
    ]} />
  </ControlCapsule>;
}

const styles = StyleSheet.create(theme => ({
  navigation: { flexDirection: 'row', flexWrap: 'wrap', alignItems: 'center',
    gap: theme.spacing.small, minWidth: 0, maxWidth: '100%' },
  // Wider only where the words of a language need it.
  collections: { minWidth: 280, flexShrink: 1 },
}));
