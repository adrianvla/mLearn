import { createContext, useContext, useEffect, useState, type PropsWithChildren } from 'react';
import { useColorScheme } from 'react-native';
import type { Language } from '@mlearn/texts';
import { builtInThemes } from '@mlearn/theme';
import { applyTheme } from '@mlearn/theme/runtime';
import type { InteractionState } from '@mlearn/ui/interaction-state';

export type ForcedState = 'none' | Exclude<keyof InteractionState, never>;
export type GallerySettings = {
  readonly scheme: 'light' | 'dark';
  readonly surface: 0 | 1 | 2;
  readonly textScale: number;
  readonly state: ForcedState;
  readonly language: Extract<Language, 'en' | 'xx-long'>;
};
type Context = { readonly settings: GallerySettings; readonly update: (change: Partial<GallerySettings>) => void };

const SettingsContext = createContext<Context | null>(null);
const [light, dark] = builtInThemes;

export function GallerySettingsProvider({ children }: PropsWithChildren) {
  const system = useColorScheme();
  const [settings, setSettings] = useState<GallerySettings>({
    scheme: system === 'dark' ? 'dark' : 'light', surface: 0, textScale: 1, state: 'none', language: 'en' });
  // The gallery renders through the product's own theme path: a built-in
  // document with the chosen text scale, applied to the active Unistyles theme.
  useEffect(() => {
    applyTheme({ ...(settings.scheme === 'dark' ? dark : light), textScale: settings.textScale });
  }, [settings.scheme, settings.textScale]);
  return <SettingsContext.Provider value={{ settings,
    update: change => setSettings(current => ({ ...current, ...change })) }}>{children}</SettingsContext.Provider>;
}

export function useGallerySettings() {
  const context = useContext(SettingsContext);
  if (!context) throw new Error('useGallerySettings outside GallerySettingsProvider');
  return context;
}

export function forcedInteraction(state: ForcedState): Partial<InteractionState> | null {
  return state === 'none' ? null : { [state]: true };
}
