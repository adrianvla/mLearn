import { useEffect, useSyncExternalStore, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { usePathname, useRouter } from 'expo-router';
import { useIsFocused } from 'expo-router/react-navigation';
import { SafeAreaInsetsContext, useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import { TabBar } from '@mlearn/ui/tab-bar';
import { useFormFactor } from '@mlearn/ui/form-factor';

const tabs = [
  { value: 'home', label: 'Home', icon: 'home', path: '/' },
  { value: 'read', label: 'Read', icon: 'book', path: '/reader' },
  { value: 'watch', label: 'Watch', icon: 'video', path: '/watch' },
  { value: 'review', label: 'Review', icon: 'clock', path: '/review' },
  { value: 'chat', label: 'Chat', icon: 'conversation', path: '/messenger' },
] as const;

const sources = new Set<object>();
const listeners = new Set<() => void>();
const publish = () => { for (const listener of listeners) listener(); };
const subscribe = (listener: () => void) => { listeners.add(listener); return () => { listeners.delete(listener); }; };

/** An opened source (book, video, conversation, session) owns the whole screen: the tabs leave
 * while it is the focused screen and return with the screen the learner goes back to.
 */
export function useSourceScreen(open: boolean) {
  const active = useIsFocused() && open;
  useEffect(() => {
    if (!active) return;
    const owner = {};
    sources.add(owner); publish();
    return () => { sources.delete(owner); publish(); };
  }, [active]);
}

/** Touch layouts reach the main activities from one bar under the navigator. Desktop keeps Home's own entries. */
export function ActivityTabs({ children }: PropsWithChildren) {
  const router = useRouter();
  const pathname = usePathname();
  const insets = useSafeAreaInsets();
  const touch = useFormFactor() !== 'desktop';
  const sourceOpen = useSyncExternalStore(subscribe, () => sources.size > 0, () => false);
  const shown = touch && !sourceOpen;
  const active = tabs.find(tab => tab.path === pathname) ?? null;
  return <View style={styles.frame}>
    {/* The bar takes the bottom inset, so the screens above it must not reserve it again. */}
    <SafeAreaInsetsContext.Provider value={shown ? { ...insets, bottom: 0 } : insets}>
      <View style={styles.frame}>{children}</View>
    </SafeAreaInsetsContext.Provider>
    {shown ? <TabBar label="Activities" value={active?.value ?? null} tabs={tabs} onValueChange={value => {
      const tab = tabs.find(item => item.value === value);
      if (!tab || tab === active) return;
      // One activity sits above Home at a time, so Back from any tab returns Home.
      if (tab.path === '/') { if (active) router.dismissTo('/'); else router.navigate('/'); }
      else if (active && active.path !== '/') router.replace(tab.path);
      else router.push(tab.path);
    }} /> : null}
  </View>;
}

const styles = StyleSheet.create({
  frame: { flex: 1, minWidth: 0, minHeight: 0 },
});
