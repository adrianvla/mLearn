import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { ESLint, RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import noColorLiteral from '../eslint/no-color-literal.mjs';
import noOwnShadow from '../eslint/no-own-shadow.mjs';
import noOwnSurface from '../eslint/no-own-surface.mjs';
import noPlatformSplit from '../eslint/no-platform-split.mjs';

RuleTester.describe = describe;
RuleTester.it = it;
RuleTester.itOnly = it.only;
const tester = new RuleTester({ languageOptions: { parser: tsParser, parserOptions: { ecmaFeatures: { jsx: true } } } });

tester.run('no-color-literal', noColorLiteral, {
  valid: [
    `const style = { color: theme.colors.text, borderColor: theme.controls.outline };`,
    `const label = 'Chapter 12';`,
    `const tint = \`\${theme.colors.text.slice(0, 7)}0D\`;`,
    `type Tone = 'white' | 'black';`,
  ],
  invalid: [
    { code: `const style = { color: '#FFF' };`, errors: [{ messageId: 'literal' }] },
    { code: `const style = { backgroundColor: 'rgba(0, 0, 0, 0.2)' };`, errors: [{ messageId: 'literal' }] },
    { code: `const shadow = \`0 4px 20px #00000080\`;`, errors: [{ messageId: 'literal' }] },
    { code: `<View style={{ color: 'white' }} />`, errors: [{ messageId: 'literal' }] },
  ],
});

tester.run('no-own-shadow', noOwnShadow, {
  valid: [
    `const style = { borderWidth: 1, backgroundColor: theme.surfaces.glass };`,
    `const filter = 'blur(8px) saturate(0.82)';`,
  ],
  invalid: [
    { code: `const style = { _web: { boxShadow: theme.elevation } };`, errors: [{ messageId: 'property', data: { name: 'boxShadow' } }] },
    { code: `const style = { textShadowRadius: 4 };`, errors: [{ messageId: 'property', data: { name: 'textShadowRadius' } }] },
    { code: `const style = { filter: \`drop-shadow(0 0 2px \${color})\` };`, errors: [{ messageId: 'dropShadow' }] },
  ],
});

tester.run('no-own-surface', noOwnSurface, {
  valid: [
    `const style = { ...surface(theme, 'card'), padding: 8 };`,
    `const style = { ...divider(theme, 'top'), gap: 4 };`,
    `const style = { backgroundColor: 'transparent', borderWidth: 0, _web: { backdropFilter: 'none' } };`,
    `const style = { borderRadius: undefined, filter: 'brightness(1.08)' };`,
    `const display = { background: theme.surfaceRoles.stage.background };`,
  ],
  invalid: [
    { code: `const style = { backgroundColor: theme.surfaces.glass };`, errors: [{ messageId: 'property', data: { name: 'backgroundColor' } }] },
    { code: `const style = { borderRadius: theme.radius + 4 };`, errors: [{ messageId: 'property', data: { name: 'borderRadius' } }] },
    { code: `const style = { borderTopWidth: 1, borderTopColor: theme.colors.border };`, errors: 2 },
    { code: `const style = { _web: { backdropFilter: theme.media.backdrop } };`, errors: [{ messageId: 'property', data: { name: 'backdropFilter' } }] },
    { code: `const display = { background: theme.media.background };`, errors: [{ messageId: 'property', data: { name: 'background' } }] },
    { code: `<View style={{ borderWidth: wide ? 1 : 0 }} />`, errors: [{ messageId: 'property', data: { name: 'borderWidth' } }] },
  ],
});

tester.run('no-platform-split', noPlatformSplit, {
  valid: [
    { code: `const touch = useWindowDimensions().width < 720;`, filename: 'packages/ui/src/Row.tsx' },
  ],
  invalid: [
    { code: `const web = Platform.OS === 'web';`, filename: 'apps/client/src/features/x/X.tsx', errors: [{ messageId: 'branch' }] },
    { code: `const gap = Platform.select({ web: 4, default: 8 });`, filename: 'packages/ui/src/X.tsx', errors: [{ messageId: 'branch' }] },
    { code: `export const x = 1;`, filename: 'packages/ui/src/X.web.tsx', errors: [{ messageId: 'file', data: { platform: 'web' } }] },
  ],
});

describe('design ratchet scope', () => {
  const eslint = new ESLint({ cwd: new URL('../..', import.meta.url).pathname });
  const rules = async file => (await eslint.calculateConfigForFile(file))?.rules ?? {};
  it('lets primitives and host own platform branches, and primitives own shadows', async () => {
    const primitive = await rules('packages/ui/src/primitives/Tooltip.tsx');
    const host = await rules('apps/client/src/host/MediaPlayer.web.tsx');
    assert.equal(primitive['mlearn/no-platform-split'], undefined);
    assert.equal(primitive['mlearn/no-own-shadow'], undefined);
    assert.equal(primitive['mlearn/no-own-surface'], undefined);
    assert.equal(host['mlearn/no-platform-split'], undefined);
    assert.equal(host['mlearn/no-own-shadow']?.[0], 2);
  });
  it('applies every ratchet to components and features', async () => {
    for (const file of ['packages/ui/src/Button.tsx', 'apps/client/src/features/watch/WatchScreen.tsx']) {
      const active = await rules(file);
      for (const rule of ['no-color-literal', 'no-own-shadow', 'no-own-surface', 'no-platform-split']) assert.equal(active[`mlearn/${rule}`]?.[0], 2, `${rule} on ${file}`);
    }
  });
});
