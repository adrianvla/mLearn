import { createContext, useContext, useMemo, useState, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { PortalHost } from '@rn-primitives/portal';
import { SafeAreaProvider } from 'react-native-safe-area-context';
import type { Language } from '@mlearn/texts';
import { TextsProvider } from '@mlearn/texts/react';
const WindowBackdrop = createContext(false);
export function useWindowBackdrop() { return useContext(WindowBackdrop); }
const SourceLift = createContext<{ readonly lift: number; readonly setLift: (value: number) => void }>({ lift: 0, setLift: () => {} });
/** How far the screens are raised so an inspected word stays above the touch drawer; the drawer sets it. */
export function useSourceLift() { return useContext(SourceLift); }
export function UIProvider({ children, windowBackdrop = false, language = 'en' }: PropsWithChildren<{ windowBackdrop?: boolean; language?: Language }>) {
  const [lift, setLift] = useState(0);
  const sourceLift = useMemo(() => ({ lift, setLift }), [lift]);
  // Portals stay outside the raised screens: the drawer that asks for the lift must not move with it.
  return <TextsProvider value={language}><WindowBackdrop.Provider value={windowBackdrop}><SafeAreaProvider><SourceLift.Provider value={sourceLift}>
    <View style={[screens, lift ? { transform: [{ translateY: -lift }] } : null]}>{children}</View>
    <PortalHost />
  </SourceLift.Provider></SafeAreaProvider></WindowBackdrop.Provider></TextsProvider>;
}
const screens = { flex: 1, minWidth: 0, minHeight: 0 } as const;
