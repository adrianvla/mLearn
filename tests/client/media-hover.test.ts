/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

type Rgb = readonly [number, number, number];

const channels = (hex: string): readonly [...Rgb, number] => {
  const parts = hex.slice(1).match(/../g)?.map(part => parseInt(part, 16)) ?? [];
  const [red, green, blue, alpha = 255] = parts;
  if (red === undefined || green === undefined || blue === undefined) throw new Error(`Not a hex colour: ${hex}`);
  return [red, green, blue, alpha / 255];
};
const over = (hex: string, below: Rgb): Rgb => {
  const [red, green, blue, alpha] = channels(hex);
  const mix = (top: number, under: number) => top * alpha + under * (1 - alpha);
  return [mix(red, below[0]), mix(green, below[1]), mix(blue, below[2])];
};
const luminance = (color: Rgb) => {
  const [red, green, blue] = color.map(value => {
    const part = value / 255;
    return part <= 0.03928 ? part / 12.92 : ((part + 0.055) / 1.055) ** 2.4;
  }) as [number, number, number];
  return 0.2126 * red + 0.7152 * green + 0.0722 * blue;
};
const contrast = (first: Rgb, second: Rgb) => {
  const [low, high] = [luminance(first), luminance(second)].sort((a, b) => a - b) as [number, number];
  return (high + 0.05) / (low + 0.05);
};

test('a button on the dark panel answers the pointer visibly and keeps its label readable', () => {
  for (const document of builtInThemes) {
    const theme = resolveTheme(document);
    const { media, colors, surfaceRoles: { control, popover } } = theme;
    const panel = over(media.panel, over(colors.background, [255, 255, 255]));
    const states = {
      control: { rest: control.media.background, hover: control.media.hover },
      popover: { rest: media.denseTranslucentPanel, hover: popover.hover },
    };
    for (const [role, { rest, hover }] of Object.entries(states)) {
      const below = over(rest, panel), shown = over(hover.background, panel);
      const outline = 'border' in hover && hover.border ? over(hover.border, panel)[0] - over(media.border, panel)[0] : 0;
      assert.ok(shown[0] - below[0] >= 14 || outline >= 60,
        `${document.id} ${role}: hover lifts the fill by ${(shown[0] - below[0]).toFixed(1)} and the outline by ${outline.toFixed(1)} of 255`);
      assert.ok(contrast(over(media.text, shown), shown) >= 4.5, `${document.id} ${role}: the label stays readable under the pointer`);
    }
    const onWhite = over(popover.hover.background, [255, 255, 255]);
    assert.ok(contrast(over(media.text, onWhite), onWhite) >= 4.5, `${document.id}: the label stays readable over a white film`);
  }
});
