import { createContext, useContext, useMemo, useState, type PropsWithChildren } from 'react';
import { View } from 'react-native';
import { PortalHost } from '@rn-primitives/portal';
import { SafeAreaProvider } from 'react-native-safe-area-context';
const WindowMaterial = createContext(false);
export function useWindowMaterial() { return useContext(WindowMaterial); }
const SourceLift = createContext<{ readonly lift: number; readonly setLift: (value: number) => void }>({ lift: 0, setLift: () => {} });
/** How far the screens are raised so an inspected word stays above the touch drawer; the drawer sets it. */
export function useSourceLift() { return useContext(SourceLift); }
export function UIProvider({ children, windowMaterial = false }: PropsWithChildren<{ windowMaterial?: boolean }>) {
  const [lift, setLift] = useState(0);
  const sourceLift = useMemo(() => ({ lift, setLift }), [lift]);
  // Portals stay outside the raised screens: the drawer that asks for the lift must not move with it.
  return <WindowMaterial.Provider value={windowMaterial}><SafeAreaProvider><SourceLift.Provider value={sourceLift}>
    <View style={[screens, lift ? { transform: [{ translateY: -lift }] } : null]}>{children}</View>
    <PortalHost />
  </SourceLift.Provider></SafeAreaProvider></WindowMaterial.Provider>;
}
const screens = { flex: 1, minWidth: 0, minHeight: 0 } as const;
