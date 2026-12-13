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
 * neutral text color; `ink` is the blend's share of the final color. Returns
 * undefined when no layer applies, so the surface keeps its neutral text color.
 */
export function wordColor(coloring: TextColoring, presentation: LinguisticPresentation | null | undefined,
    status: string | undefined, text: string): string | undefined {
    const neutral = parse(text);
    if (!presentation || !neutral) return undefined;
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
    const [red, green, blue] = mix(faded, neutral, coloring.ink).map(Math.round);
    return `rgb(${red}, ${green}, ${blue})`;
}
