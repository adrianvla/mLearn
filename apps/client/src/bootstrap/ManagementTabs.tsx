import { Tabs } from 'expo-router';

// Only these bounded management views retain their presentation state.
// Activity workspaces keep the root Stack's existing resource lifetimes.
export function ManagementTabs() {
  return <Tabs initialRouteName="index" backBehavior="history" tabBar={() => null}
    // Scenes are transparent so the native window material shows through; an unfocused scene is
    // therefore hidden (still mounted, keeping its state) rather than left beneath the focused one.
    // These options are only worked out when the tabs are drawn, which a theme change also does while another activity
    // lies above them. `navigation.isFocused()` is false for every view then, so the view of the tabs' own state counts.
    screenOptions={({ navigation, route }) => {
      const { routes, index } = navigation.getState();
      return { headerShown: false,
        sceneStyle: [{ backgroundColor: 'transparent' }, routes[index].key !== route.key && { display: 'none' }] };
    }}>
    <Tabs.Screen name="index" />
    <Tabs.Screen name="plan" />
    <Tabs.Screen name="knowledge" />
    <Tabs.Screen name="materials" />
  </Tabs>;
}
