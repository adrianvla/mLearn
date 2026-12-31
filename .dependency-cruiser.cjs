// Layers (see OWNERSHIP.md): tokens -> primitives -> components -> features -> screens.
// A layer imports only from layers to its left. host is isolated: only bootstrap,
// the composition root, wires it in. Existing violations are recorded in
// .dependency-cruiser-known-violations.json; only new ones fail (npm run check:deps).
const tokens = '^packages/(theme|contracts|texts)/';
const primitives = '^packages/ui/src/primitives/';
const components = '^packages/ui/src/(?!primitives/)';
const features = '^apps/client/src/features/';
const screens = '^apps/client/src/app/';
const host = '^apps/client/src/host/';
const bootstrap = '^apps/client/src/bootstrap/';

module.exports = {
  forbidden: [
    { name: 'tokens-are-the-base', severity: 'error',
      comment: 'Tokens (theme, texts, generated contracts) depend on no UI or app layer.',
      from: { path: tokens }, to: { path: `^packages/(ui|runtime-client)/|^apps/` } },
    { name: 'primitives-below-components', severity: 'error',
      comment: 'Primitives build on tokens only, never on components or the app.',
      from: { path: primitives }, to: { path: `${components}|^apps/` } },
    { name: 'components-below-features', severity: 'error',
      comment: 'Shared components never reach into the app or its services.',
      from: { path: '^packages/ui/' }, to: { path: '^apps/|^packages/runtime-client/' } },
    { name: 'features-below-screens', severity: 'error',
      comment: 'Features are composed by screens (routes), never the other way round.',
      from: { path: features }, to: { path: screens } },
    { name: 'host-isolated', severity: 'error',
      comment: 'Only the host and bootstrap (composition root) import host adapters.',
      from: { pathNot: `${host}|${bootstrap}` }, to: { path: host } },
    { name: 'host-below-features', severity: 'error',
      comment: 'Host adapters expose platform capabilities; they never import features or screens.',
      from: { path: host }, to: { path: `${features}|${screens}` } },
    { name: 'no-cross-feature-internals', severity: 'error',
      comment: 'Another feature is reached only through its public index.',
      from: { path: '^apps/client/src/features/([^/]+)/' },
      to: { path: '^apps/client/src/features/[^/]+/', pathNot: ['^apps/client/src/features/$1/', '^apps/client/src/features/[^/]+/index\\.tsx?$'] } },
  ],
  options: {
    doNotFollow: { path: 'node_modules' },
    exclude: { path: '(^|/)(dist|generated|\\.expo)/' },
    tsConfig: { fileName: 'apps/client/tsconfig.json' },
    tsPreCompilationDeps: true,
    enhancedResolveOptions: {
      exportsFields: ['exports'],
      conditionNames: ['import', 'require', 'node', 'default', 'types'],
      extensions: ['.ts', '.tsx', '.js', '.mjs', '.cjs', '.json'],
    },
    reporterOptions: { text: { highlightFocused: true } },
  },
};
