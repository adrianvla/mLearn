import { createContext, forwardRef, useContext, type PropsWithChildren } from 'react';
import { View, type ViewProps } from 'react-native';
import { StyleSheet } from 'react-native-unistyles';
import type { SurfaceRole } from '@mlearn/theme';
import { surface, type SurfaceOptions } from './Surface';

/** What the things on a surface are drawn on: the page in the colours of the theme, or media, which is dark in every theme. */
export type Ground = 'content' | 'media';
/** Controls, texts and notices read it. Nobody passes it to them. */
export const GroundContext = createContext<Ground>('content');
export const useGround = () => useContext(GroundContext);

const theme: Ground = 'content', dark: Ground = 'media';
/** A part of what it lies on, such as a well in a panel. */
const same = null;
const grounds: Record<SurfaceRole, Ground | typeof same> = {
  window: theme, page: theme, pane: theme, bar: theme, tile: theme, raised: theme, message: theme, authoredMessage: theme, scrim: theme,
  stage: dark, overlay: dark, overlayBar: dark, popover: dark, translation: dark, meaning: dark, grammar: dark,
  inset: same, keycap: same, control: same, choice: same, word: same, accent: same, quiet: same, pill: same, readingCover: same, bare: same,
};

/** The ground of a surface that is drawn in several layers. Inside a portal: what is drawn elsewhere loses it on phones. */
export function OnSurface({ role, children }: PropsWithChildren<{ readonly role: SurfaceRole }>) {
  const around = useGround();
  return <GroundContext.Provider value={grounds[role] ?? around}>{children}</GroundContext.Provider>;
}

/** Draws a role and is the ground of everything in it. `style` is its layout only. */
export const Surface = forwardRef<View, Omit<ViewProps, 'role'> & { readonly role: SurfaceRole; readonly look?: Omit<SurfaceOptions, 'media'> }>(
  function Surface({ role, look, style, children, ...props }, ref) {
    const media = useGround() === 'media';
    return <View {...props} ref={ref} style={[styles.look(role, look, media), style]}><OnSurface role={role}>{children}</OnSurface></View>;
  });

const styles = StyleSheet.create(theme => ({
  look: (role: SurfaceRole, options: Omit<SurfaceOptions, 'media'> | undefined, media: boolean) => surface(theme, role, { ...options, media }),
}));
