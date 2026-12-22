import { initialTheme, resolveTheme } from '@mlearn/theme';

export const caption = { fontSize: 14, lineHeight: 21, fontWeight: 400, _web: { fontFamily: 'Helvetica Neue, sans-serif' } } as const;
export const documentDisplay = { color: '#808080', knownColor: '#808080', background: resolveTheme(initialTheme).surfaceRoles.stage.background, fontFamily: 'Helvetica Neue, sans-serif',
  textScale: 1, caption, muted: '#8A8A8A' };
