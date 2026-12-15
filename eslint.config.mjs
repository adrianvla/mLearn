// ESLint carries only rules the TypeScript-AST policy checks (npm run lint) do not.
import tsParser from '@typescript-eslint/parser';
import interactionState from './tools/eslint/interaction-state.mjs';

export default [
  { ignores: ['**/node_modules/**', '**/dist/**', '**/.expo/**', 'apps/*/ios/**', 'apps/*/android/**', '**/generated/**'] },
  {
    files: ['apps/client/src/**/*.{ts,tsx}', 'apps/ui-gallery/{src,fixtures}/**/*.{ts,tsx}', 'packages/ui/src/**/*.{ts,tsx}'],
    ignores: ['packages/ui/src/primitives/**'],
    languageOptions: { parser: tsParser, parserOptions: { ecmaFeatures: { jsx: true } } },
    plugins: { mlearn: { rules: { 'interaction-state': interactionState } } },
    rules: { 'mlearn/interaction-state': 'error' },
  },
];
