import { NativeTabs } from 'expo-router/unstable-native-tabs';
import { useUnistyles } from 'react-native-unistyles';
import { text } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';

// Only these bounded management views retain their presentation state; the platform tab
// controller keeps each scene mounted. Activity workspaces keep the root Stack's lifetimes.
// The bar stays beneath the software keyboard (tabBarRespectsIMEInsets is left off).
export function ManagementTabs() {
  const read = useTexts();
  const { theme } = useUnistyles();
  const scene = { backgroundColor: 'transparent' };
  return <NativeTabs backBehavior="history" tintColor={theme.colors.accent}
    iconColor={{ default: theme.colors.muted, selected: theme.colors.accent }}
    labelStyle={{ default: { color: theme.colors.muted }, selected: { color: theme.colors.accent } }}>
    <NativeTabs.Trigger name="index" accessibilityLabel={read(text('place.home'))} contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="house" md="home" />
      <NativeTabs.Trigger.Label>{read(text('place.home'))}</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="plan" accessibilityLabel={read(text('place.plan'))} contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="calendar" md="calendar_month" />
      <NativeTabs.Trigger.Label>{read(text('place.plan'))}</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="knowledge" accessibilityLabel={read(text('place.knowledge'))} contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="brain.head.profile" md="psychology" />
      <NativeTabs.Trigger.Label>{read(text('place.knowledge'))}</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
    <NativeTabs.Trigger name="materials" accessibilityLabel={read(text('place.material'))} contentStyle={scene}>
      <NativeTabs.Trigger.Icon sf="books.vertical" md="library_books" />
      <NativeTabs.Trigger.Label>{read(text('place.material'))}</NativeTabs.Trigger.Label>
    </NativeTabs.Trigger>
  </NativeTabs>;
}
