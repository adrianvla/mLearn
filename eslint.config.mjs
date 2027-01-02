// ESLint carries only rules the TypeScript-AST policy checks (npm run lint) do not.
// The design ratchets start from eslint-suppressions.json: existing violations are
// recorded there and only new ones fail. Fixing one requires --prune-suppressions.
import tsParser from '@typescript-eslint/parser';
import interactionState from './tools/eslint/interaction-state.mjs';
import noBarePortal from './tools/eslint/no-bare-portal.mjs';
import noColorLiteral from './tools/eslint/no-color-literal.mjs';
import noOwnShadow from './tools/eslint/no-own-shadow.mjs';
import noOwnSurface from './tools/eslint/no-own-surface.mjs';
import noPlatformSplit from './tools/eslint/no-platform-split.mjs';

const mlearn = { rules: { 'interaction-state': interactionState, 'no-bare-portal': noBarePortal, 'no-color-literal': noColorLiteral,
  'no-own-shadow': noOwnShadow, 'no-own-surface': noOwnSurface, 'no-platform-split': noPlatformSplit } };
const files = ['apps/client/src/**/*.{ts,tsx}', 'apps/ui-gallery/{src,fixtures}/**/*.{ts,tsx}', 'packages/ui/src/**/*.{ts,tsx}'];

export default [
  { ignores: ['**/node_modules/**', '**/dist/**', '**/.expo/**', 'apps/*/ios/**', 'apps/*/android/**', '**/generated/**'] },
  { files, languageOptions: { parser: tsParser, parserOptions: { ecmaFeatures: { jsx: true } } }, plugins: { mlearn } },
  { files, ignores: ['packages/ui/src/primitives/**'],
    rules: { 'mlearn/interaction-state': 'error', 'mlearn/no-own-shadow': 'error', 'mlearn/no-own-surface': 'error' } },
  { files, rules: { 'mlearn/no-color-literal': 'error', 'mlearn/no-bare-portal': 'error' } },
  { files, ignores: ['packages/ui/src/primitives/**', 'apps/client/src/host/**',
    // The one platform split of the composition root: which tab bar the app has.
    'apps/client/src/bootstrap/{tabBar,ManagementTabs}.native.{ts,tsx}'], rules: { 'mlearn/no-platform-split': 'error' } },
];
