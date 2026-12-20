import { documentSurfaces } from '@mlearn/theme/document';

// Travels with the web material, not a separate claim on the component.
export const webRole = (role: string) => ({ '--mlearn-surface': role });

/** Raw document buttons run without a Unistyles registry. */
export function documentSurface(role: keyof typeof documentSurfaces) {
  return { ...webRole(role), background: documentSurfaces[role].background, border: 0 };
}
