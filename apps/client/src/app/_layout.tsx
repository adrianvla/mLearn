import { DarkTheme, DefaultTheme, Stack, ThemeProvider } from 'expo-router';
import { useUnistyles } from 'react-native-unistyles';
import { RuntimeProvider } from '../bootstrap/RuntimeProvider';
import { ExternalDefinitionEntry } from '../bootstrap/ExternalDefinitionEntry';
import { ActivityTabs } from '../bootstrap/ActivityTabs';

export default function RootLayout() {
  const { theme } = useUnistyles();
  const navigationTheme = theme.shell.light ? DefaultTheme : DarkTheme;
  return <RuntimeProvider><ThemeProvider value={{ ...navigationTheme,
    colors: { ...navigationTheme.colors, background: 'transparent' } }}>
    <ActivityTabs><Stack screenOptions={{ headerShown: false, contentStyle: { backgroundColor: 'transparent' } }} /></ActivityTabs>
    <ExternalDefinitionEntry />
  </ThemeProvider></RuntimeProvider>;
}
