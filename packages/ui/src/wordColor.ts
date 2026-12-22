import type { LinguisticPresentation, TextColoring } from '@mlearn/contracts';

type Rgb = readonly number[];

function parse(color: string | null | undefined): Rgb | null {
    const match = color?.trim().match(/^#([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/iu);
    if (!match) return null;
    const hex = match[1].length === 3 ? [...match[1]].map(digit => digit + digit).join('') : match[1].slice(0, 6);
    return [0, 2, 4].map(offset => Number.parseInt(hex.slice(offset, offset + 2), 16));
}

const mix = (from: Rgb, to: Rgb, share: number): Rgb =>
    from.map((channel, index) => channel * share + to[index] * (1 - share));

const luminance = (color: Rgb) => {
    const [red, green, blue] = color.map(channel => {
        const value = channel / 255;
        return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
    });
    return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};
const contrast = (a: Rgb, b: Rgb) => {
    const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
    return (light + 0.05) / (dark + 0.05);
};
/** Body text keeps 4.5:1 against its surface (DESIGN-RUBRIC Legibility). */
const legible = 4.5;

/** The surface a word is drawn on: its neutral ink and the background behind it. */
export interface WordSurface { readonly text: string; readonly background: string }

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
    const background = parse(surface.background);
    if (!presentation || !neutral || !background) return undefined;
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
    const shown = status === 'claimed_known' || status === 'assessed_known';
    const faded = shown ? mix(blend, neutral, 1 - coloring.knownFade) : blend;
    let color = mix(faded, neutral, coloring.ink);
    // Each step keeps 85% of the color; the neutral ink itself is the floor.
    for (let step = 0; step < 32 && contrast(color, background) < legible; step += 1) color = mix(color, neutral, 0.85);
    const [red, green, blue] = color.map(Math.round);
    return `rgb(${red}, ${green}, ${blue})`;
}
