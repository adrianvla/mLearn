import type { LinguisticPresentation, TextColoring } from '@mlearn/contracts';
import { levelColors, washAlpha } from '@mlearn/theme/document';

import { black, contrast, css, legibleOn, mix, parseHex as parse, white, type Rgb } from './primitives/Contrast';

/** Whether a word is drawn as known. The "?" says where a state comes from, not how sure it is, so it does not matter here. */
export const isKnown = (state: string | undefined) => state === 'known' || state === 'inferred_known';
export const isUnknown = (state: string | undefined) => state === 'unknown' || state === 'inferred_unknown';
/** The state as a screen reader says it, with the "?" the screen shows. */
export const spokenState = (state: string) => state.startsWith('inferred_') ? `${state.slice('inferred_'.length)}?` : state.replaceAll('_', ' ');

/** The surface a word is drawn on: its neutral ink and the colour of the page behind it. */
export interface WordSurface { readonly text: string; readonly page: string }

/** The color one layer contributes, or null when the word does not carry that property.
 * A contour counts only when the word's contours agree on one color. */
function layerColor(property: string, presentation: LinguisticPresentation): Rgb | null {
    if (property === 'contour') {
        const colors = new Set(presentation.contours.flatMap(contour => contour.color ? [contour.color.toLowerCase()] : []));
        return colors.size === 1 ? parse([...colors][0]) : null;
    }
    const [kind, prefix] = [property.slice(0, property.indexOf(':')), property.slice(property.indexOf(':') + 1)];
    const declared = kind === 'label' ? presentation.labels : kind === 'property' ? presentation.properties ?? [] : [];
    return parse(declared.find(value => value.id.startsWith(prefix) && value.color)?.color);
}

/**
 * The one text-color renderer for annotated words (FEATURES INS-15). Layer colors
 * blend by weight; Knowledge the learner has shown fades the blend toward the
 * neutral text color; `ink` is the blend's share of the final color. A color
 * that would fall under 4.5:1 on the surface moves toward the neutral ink until
 * it reads. Returns undefined when no layer applies, so the surface keeps its
 * neutral text color.
 */
export function wordColor(coloring: TextColoring, presentation: LinguisticPresentation | null | undefined,
    status: string | undefined, surface: WordSurface): string | undefined {
    const neutral = parse(surface.text);
    const page = parse(surface.page);
    if (!presentation || !neutral || !page) return undefined;
    let weight = 0;
    let sum: Rgb = [0, 0, 0];
    for (const layer of coloring.layers) {
        const color = layerColor(layer.property, presentation);
        if (!color) continue;
        weight += layer.weight;
        sum = sum.map((channel, index) => channel + color[index] * layer.weight);
    }
    if (!weight) return undefined;
    const blend = sum.map(channel => channel / weight);
    const shown = isKnown(status);
    const faded = shown ? mix(blend, neutral, 1 - coloring.knownFade) : blend;
    return css(legibleOn(mix(faded, neutral, coloring.ink), neutral, page));
}

/** One ink for a level's stars and digit: its colour, moved toward the page's opposite until it reads at 4.5:1,
 * also while the word is washed under the pointer.
 * `glow` is light around the stars, so only a dark page has it; on a light one it is a grey smudge. */
export function levelInk(rank: number, page: string): { readonly color: string; readonly glow: boolean } {
    const own = levelColors[rank - 1] ?? levelColors[0];
    const [ink, behind] = [parse(own), parse(page)];
    if (!ink || !behind) return { color: own, glow: false };
    const dark = contrast(white, behind) > contrast(black, behind);
    const toward = dark ? white : black;
    const washed = mix(behind, toward, 1 - Number.parseInt(dark ? washAlpha.dark : washAlpha.light, 16) / 255);
    return { color: css(legibleOn(ink, toward, washed)), glow: dark };
}
