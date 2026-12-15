import { useState, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { usePathname, useRouter } from 'expo-router';
import { SourceScreenContext } from '../features/navigation';
import { SafeAreaInsetsContext, useSafeAreaInsets } from 'react-native-safe-area-context';
import { StyleSheet } from 'react-native-unistyles';
import { TabBar } from '@mlearn/ui/tab-bar';
import { useFormFactor, useSoftKeyboard } from '@mlearn/ui/form-factor';

const tabs = [
  { value: 'home', label: 'Home', icon: 'home', path: '/' },
  { value: 'read', label: 'Read', icon: 'book', path: '/reader' },
  { value: 'watch', label: 'Watch', icon: 'video', path: '/watch' },
  { value: 'review', label: 'Review', icon: 'clock', path: '/review' },
  { value: 'chat', label: 'Chat', icon: 'conversation', path: '/messenger' },
] as const;

/** Touch layouts reach the main activities from one bar under the navigator. Desktop keeps Home's own entries. */
export function ActivityTabs({ children }: PropsWithChildren) {
  const router = useRouter();
  const pathname = usePathname();
  const insets = useSafeAreaInsets();
  const touch = useFormFactor() !== 'desktop';
  const [sourceScreens, setSourceScreens] = useState(0);
  // The keyboard covers the bar; it must not ride up between the composer and the keys.
  const keyboard = useSoftKeyboard();
  const shown = touch && sourceScreens === 0 && !keyboard;
  const active = tabs.find(tab => tab.path === pathname) ?? null;
  return <View style={styles.frame}>
    {/* The bar takes the bottom inset, so the screens above it must not reserve it again. */}
    <SafeAreaInsetsContext.Provider value={shown ? { ...insets, bottom: 0 } : insets}>
      <SourceScreenContext.Provider value={setSourceScreens}>
        <View style={styles.frame}>{children}</View>
      </SourceScreenContext.Provider>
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
