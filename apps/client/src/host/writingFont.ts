import type { WritingFont } from '@mlearn/ui/writing';

/** What the desktop host knows about a writing. `by_language`: its web view picks the right font by the language alone. */
export type SystemFont = { readonly state: 'by_language' } | { readonly state: 'font'; readonly family: string; readonly serif: string | null } | { readonly state: 'missing' };

/** The generic family at the end of a font list takes any font of the system, so the right one goes before it. A text that
 * asks for nothing but a generic family, such as serif, keeps that one for its own letters. */
export function desktopWritingFont(font: SystemFont): WritingFont {
  if (font.state === 'missing') return { state: 'missing' };
  if (font.state === 'by_language') return { state: 'drawn' };
  const { family: plain, serif } = font;
  return { state: 'drawn', family: base => {
    const generic = base.lastIndexOf(',');
    const family = JSON.stringify(base.slice(generic + 1).trim() === 'serif' ? serif ?? plain : plain);
    return generic < 0 ? `${base}, ${family}` : `${base.slice(0, generic)}, ${family}${base.slice(generic)}`;
  } };
}

/** A writing with its likeliest script and region, by which the systems name what a font is for. */
export function likelyWriting(tag: string) {
  try {
    const { language, script, region } = new Intl.Locale(tag).maximize();
    return { tag, language, script: script ?? null, region: region ?? null };
  } catch {
    // A private name, or one that nobody registered. No font says that it is for `x`.
    return { tag, language: 'x', script: null, region: null };
  }
}
