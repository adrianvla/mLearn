export type Rgb = readonly number[];

export const white: Rgb = [255, 255, 255];
export const black: Rgb = [0, 0, 0];

/** `#rgb`, `#rrggbb` or `#rrggbbaa` as opaque channels (alpha is ignored), or null for anything else. */
export function parseHex(color: string | null | undefined): Rgb | null {
  const match = color?.trim().match(/^#([\da-f]{3}|[\da-f]{6}|[\da-f]{8})$/iu);
  if (!match) return null;
  const hex = match[1].length === 3 ? [...match[1]].map(digit => digit + digit).join('') : match[1].slice(0, 6);
  return [0, 2, 4].map(offset => Number.parseInt(hex.slice(offset, offset + 2), 16));
}

/** `share` of `from`, the rest of `to`. */
export const mix = (from: Rgb, to: Rgb, share: number): Rgb =>
  from.map((channel, index) => channel * share + to[index] * (1 - share));

/** A theme fill laid over an opaque colour, with the alpha of a `#rrggbbaa`. */
export function layer(fill: string, base: Rgb): Rgb {
  const color = parseHex(fill);
  return color ? mix(color, base, fill.length === 9 ? Number.parseInt(fill.slice(7), 16) / 255 : 1) : base;
}

const luminance = (color: Rgb) => {
  const [red, green, blue] = color.map(channel => {
    const value = channel / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};

export const contrast = (a: Rgb, b: Rgb) => {
  const [light, dark] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (light + 0.05) / (dark + 0.05);
};

/** Body text keeps 4.5:1 against its surface (DESIGN-RUBRIC Legibility). */
export const legibleContrast = 4.5;

/** `color` moved toward `toward` in steps that keep 85% of it, until it reads at 4.5:1 on `background`; `toward` itself is the floor. */
export function legibleOn(color: Rgb, toward: Rgb, background: Rgb): Rgb {
  let ink = color;
  for (let step = 0; step < 32 && contrast(ink, background) < legibleContrast; step += 1) ink = mix(ink, toward, 0.85);
  return ink;
}

export const css = (color: Rgb) => `rgb(${color.map(Math.round).join(', ')})`;
