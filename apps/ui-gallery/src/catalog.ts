import type { ComponentType } from 'react';
import uiManifest from '../../../packages/ui/package.json';
import extracted from './generated/props.json';

export type PropKind = 'union' | 'boolean' | 'string' | 'number' | 'function' | 'node' | 'element' | 'array' | 'object';
export type PropMeta = {
  readonly name: string;
  readonly required: boolean;
  readonly kind: PropKind;
  readonly values?: readonly (string | number | boolean)[];
  readonly nullable?: boolean;
  readonly type: string;
};
/** hook: uses useInteractionState; composed: only through a control that does; own: handles interaction itself. */
export type Interaction = 'hook' | 'composed' | 'own' | 'none';
export type CatalogEntry = {
  readonly id: string;
  readonly module: string;
  readonly name: string;
  readonly component?: ComponentType<Record<string, unknown>>;
  readonly props: readonly PropMeta[];
  readonly interaction?: Interaction;
  /** Why this export cannot be rendered at all. */
  readonly problem?: string;
};
type Extracted = { readonly modules: Record<string, { readonly file: string;
  readonly components: Record<string, { readonly props: readonly PropMeta[]; readonly interaction: Interaction }> }> };

// Same rule as scripts/extract-props.mjs: capitalised, not CONSTANT_CASE.
const componentName = /^[A-Z](?=[A-Za-z0-9]*[a-z])[A-Za-z0-9]*$/;
const wrapped = new Set([Symbol.for('react.forward_ref'), Symbol.for('react.memo')]);
// Platform files (Button.web.tsx) are reached through their public module, never directly.
const sources = require.context('../../../packages/ui/src', false, /(?:^|\/)[^./]+\.tsx?$/);
const sourceKeys = new Set(sources.keys().map(key => key.replace(/^\.\//, '')));

function isComponent(value: unknown): value is ComponentType<Record<string, unknown>> {
  if (typeof value === 'function') return true;
  return typeof value === 'object' && value !== null && wrapped.has((value as { $$typeof?: symbol }).$$typeof as symbol);
}

function moduleEntries(module: string, target: string): CatalogEntry[] {
  const meta = (extracted as Extracted).modules[module]?.components ?? {};
  const file = target.replace(/^\.\/src\//, '');
  const expected = Object.keys(meta);
  const fail = (problem: string) => (expected.length ? expected : ['(module)'])
    .map(name => ({ id: `${module}#${name}`, module, name, props: meta[name]?.props ?? [], problem }));
  if (!sourceKeys.has(file)) return fail(`${file} was not found by require.context.`);
  let exports: Record<string, unknown>;
  try { exports = sources(`./${file}`) as Record<string, unknown>; }
  catch (error) { return fail(`Module failed to load: ${error instanceof Error ? error.message : String(error)}`); }
  const runtime = Object.keys(exports).filter(name => componentName.test(name) && isComponent(exports[name]));
  return [...new Set([...runtime, ...expected])].sort().map(name => {
    const id = `${module}#${name}`;
    const found = runtime.includes(name);
    const props = meta[name];
    if (!found) return { id, module, name, props: props?.props ?? [], problem: 'Declared as a component in TypeScript but not exported at runtime.' };
    return { id, module, name, component: exports[name] as CatalogEntry['component'], props: props?.props ?? [],
      interaction: props?.interaction,
      problem: props ? undefined : 'No prop metadata. Run `npm run props -w @mlearn/ui-gallery` (or the dev script, which watches).' };
  });
}

/** Every component exported from @mlearn/ui, discovered from its exports map and sources. */
export const catalog: readonly CatalogEntry[] = Object.entries(uiManifest.exports as Record<string, string>)
  .sort(([left], [right]) => left.localeCompare(right))
  .flatMap(([subpath, target]) => moduleEntries(`@mlearn/ui/${subpath.slice(2)}`, target));
