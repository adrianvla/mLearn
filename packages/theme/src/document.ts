// Static materials for the isolated DOM renderer. No registry or runtime imports.
export const documentSurfaces = {
  bare: { background: 'transparent' },
  readingCover: { background: '#FFFFFF' },
} as const;

/** The colour of each level, lowest rank first, as it shows on a dark page. `levelInk` in `@mlearn/ui` makes it read on any page. */
export const levelColors = ['#ff0017', '#0092ff', '#00d300', '#ff5a00', '#ff00ff', '#ffe600', '#6e6e6e'] as const;
