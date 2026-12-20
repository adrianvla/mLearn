import { Tabs } from 'expo-router';
import { NativeTabs } from 'expo-router/unstable-native-tabs';
import { Platform } from 'react-native';
import { useUnistyles } from 'react-native-unistyles';

// PROBE — DEFAULT — review: Android uses the screen-header navigation of ManagementTabs.tsx.
export function ManagementTabs() {
  return Platform.OS === 'ios' ? <NativeManagementTabs /> : <Tabs initialRouteName="index" backBehavior="history" tabBar={() => null}
    screenOptions={({ navigation }) => ({ headerShown: false,
      sceneStyle: [{ backgroundColor: 'transparent' }, !navigation.isFocused() && { display: 'none' }] })}>
    <Tabs.Screen name="index" />
    <Tabs.Screen name="plan" />
    <Tabs.Screen name="knowledge" />
    <Tabs.Screen name="materials" />
  </Tabs>;
}

// Only these bounded management views retain their presentation state; the platform tab
// controller keeps each scene mounted. Activity workspaces keep the root Stack's lifetimes.
// The bar stays beneath the software keyboard (tabBarRespectsIMEInsets is left off).
function NativeManagementTabs() {
  const { theme } = useUnistyles();
  const scene = { backgroundColor: 'transparent' };
  return <NativeTabs backBehavior="history" tintColor={theme.colors.accent}
    iconColor={{ default: theme.colors.muted, selected: theme.colors.accent }}
    labelStyle={{ default: { color: theme.colors.muted }, selected: { color: theme.colors.accent } }}>
    <NativeTabs.Trigger name="index" accessibilityLabel="Home" contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="house" md="home" />
      <NativeTabs.Trigger.Label>Home</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="plan" accessibilityLabel="Plan" contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="calendar" md="calendar_month" />
      <NativeTabs.Trigger.Label>Plan</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="knowledge" accessibilityLabel="Knowledge" contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="brain.head.profile" md="psychology" />
      <NativeTabs.Trigger.Label>Knowledge</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="materials" accessibilityLabel="Material" contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="books.vertical" md="library_books" />
      <NativeTabs.Trigger.Label>Material</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
  </NativeTabs>;
}
