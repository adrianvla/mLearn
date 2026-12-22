import type { ComponentType, ReactNode } from 'react';

/** Optional overrides in apps/ui-gallery/fixtures/<ComponentName>.gallery.tsx (default export). */
export type GalleryFixture = {
  /** Props given to every variant; a prop set here is no longer a variant axis. */
  readonly props?: Record<string, unknown>;
  /** Extra or replacement axes for the generated cartesian product. */
  readonly axes?: Record<string, readonly unknown[]>;
  /** Generated axes to leave at their default. */
  readonly omit?: readonly string[];
  /** Hand-written states rendered after the generated ones. */
  readonly variants?: readonly { readonly name: string; readonly props: Record<string, unknown> }[];
  /** Maximum generated combinations (default 24). */
  readonly cap?: number;
  /** Fixed preview height for overlays and panels that fill their container. */
  readonly height?: number;
  /** `media`: the component is only drawn over video or the media panel, so every variant is staged there. */
  readonly stage?: 'media';
  /** Why the component draws nothing on web (a native-only accessory); the gallery check then accepts an empty card. */
  readonly empty?: string;
  /** Renders each variant through a harness, e.g. to hold the open state of an overlay. */
  readonly render?: (Component: ComponentType<Record<string, unknown>>, props: Record<string, unknown>) => ReactNode;
};

const files = require.context('../fixtures', false, /\.gallery\.tsx$/);
export function fixtureFor(name: string): GalleryFixture | undefined {
  const key = files.keys().find(file => file.replace(/^.*\//, '') === `${name}.gallery.tsx`);
  return key ? (files(key) as { default: GalleryFixture }).default : undefined;
}
