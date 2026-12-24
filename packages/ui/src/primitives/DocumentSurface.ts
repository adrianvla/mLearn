import { documentSurfaces } from '@mlearn/theme/document';

// Travels with the web material, not a separate claim on the component.
export const webRole = (role: string) => ({ '--mlearn-surface': role });

/** Raw document buttons run without a Unistyles registry. */
export function documentSurface(role: keyof typeof documentSurfaces) {
  return { ...webRole(role), background: documentSurfaces[role].background, border: 0 };
}

/** How a word looks in each state, as plain values (`wordMaterial` in `Surface.ts` takes them from the theme): a
 * document renderer without a theme registry receives them with its display. */
export type WordMaterial = { readonly background: string; readonly hover: string; readonly selected: string;
  readonly radius?: number; readonly pressed: string;
  readonly ring: { readonly outlineWidth: number; readonly outlineColor: string; readonly outlineOffset: number } };

/** A raw DOM word in its state: the selection tint while its Inspector is open, otherwise the hover wash under the
 * pointer or a press, otherwise no fill; a press also sets the word in, as every pressed control is. The app's ring
 * replaces the browser outline, for keyboard focus only. */
export function wordSurface(material: WordMaterial, state: { readonly hovered: boolean; readonly pressed: boolean;
  readonly focused: boolean; readonly inspected: boolean }) {
  return { ...webRole('word'), border: 0, borderRadius: material.radius,
    background: state.inspected ? material.selected : state.hovered || state.pressed ? material.hover : material.background,
    boxShadow: state.pressed ? material.pressed : undefined,
    ...(state.focused ? { ...material.ring, outlineStyle: 'solid' as const } : { outlineStyle: 'none' as const }) };
}
