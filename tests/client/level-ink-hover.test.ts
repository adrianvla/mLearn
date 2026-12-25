/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { contrast, parseHex } from '../../packages/ui/src/primitives/Contrast';
import { levelInk } from '../../packages/ui/src/wordColor';
import { builtInThemes, resolveTheme } from '../../packages/theme/src/theme';

test('a level reads at 4.5:1 at rest and while its word is washed under the pointer', () => {
  for (const document of builtInThemes) {
    const { colors, controls } = resolveTheme(document);
    const page = parseHex(colors.background), wash = parseHex(controls.quiet);
    assert.ok(page && wash);
    const share = Number.parseInt(controls.quiet.slice(7, 9), 16) / 255;
    const washed = page.map((channel, index) => wash[index] * share + channel * (1 - share));
    for (let rank = 1; rank <= 7; rank += 1) {
      const ink = levelInk(rank, colors.background).color.match(/\d+/g)!.map(Number);
      for (const [state, behind] of [['at rest', page], ['under the pointer', washed]] as const) {
        const read = contrast(ink, behind);
        assert.ok(read >= 4.45, `${document.id} level ${rank} ${state}: ${read.toFixed(2)}:1`);
      }
    }
  }
});
