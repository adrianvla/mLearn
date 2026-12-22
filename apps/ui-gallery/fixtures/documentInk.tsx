import type { ComponentType } from 'react';
import { useUnistyles } from 'react-native-unistyles';

/** Document words inherit their ink from the document block around them; the gallery supplies the theme's. */
export function DocumentInk({ Component, props }: { readonly Component: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown> }) {
  const { theme } = useUnistyles();
  return <span style={{ color: theme.colors.text }}><Component {...props} /></span>;
}
