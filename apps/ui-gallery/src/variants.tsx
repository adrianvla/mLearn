import { lengthened } from '@mlearn/texts';
import { Text, textOnMedia } from '@mlearn/ui/text';
import type { PropMeta } from './catalog';
import type { GalleryFixture } from './fixtures';

export type Variant = { readonly key: string; readonly label: string; readonly props: Record<string, unknown> };
const defaultCap = 24;
const noop = () => {};

/** The sample texts of a variant as the long language has them, also those of its options, so that a narrow place shows. */
export function lengthenedProps(meta: readonly PropMeta[], props: Record<string, unknown>): Record<string, unknown> {
  const long = (value: unknown) => typeof value === 'string' && !/[{}]/u.test(value) ? lengthened(value) : value;
  const texts = new Set(meta.filter(prop => prop.kind === 'string' && !/^(?:value|testID|color|ink|writing)$/u.test(prop.name)).map(prop => prop.name));
  return Object.fromEntries(Object.entries(props).map(([name, value]) => [name, texts.has(name) ? long(value)
    : Array.isArray(value) ? value.map((item: unknown) => typeof item === 'object' && item !== null && 'label' in item ? { ...item, label: long(item.label) } : item) : value]));
}

function humanize(name: string) {
  const words = name.replace(/([a-z0-9])([A-Z])/g, '$1 $2').toLowerCase();
  return words.charAt(0).toUpperCase() + words.slice(1);
}

/** A media-tone variant is drawn over video or the media panel in the product, so it is staged there too. */
const mediaValue = (value: unknown) => typeof value === 'string'
  && (value.startsWith('media') || value === 'capsule' || textOnMedia(value));
export const stagedOnMedia = (props: Record<string, unknown>) => Object.values(props).some(mediaValue);

/** A typed stand-in so a required prop never blocks rendering; a fixture replaces it. Text stand-ins take the
 * ink of the stage they are drawn on. */
function placeholder(prop: PropMeta, media: boolean): unknown {
  switch (prop.kind) {
    case 'string': return humanize(prop.name);
    case 'number': return 1;
    case 'boolean': return false;
    case 'union': return prop.values?.[0];
    case 'function': return noop;
    case 'node':
    case 'element': return <Text tone={media ? 'media' : 'content'}>{prop.name === 'children' ? 'Content' : humanize(prop.name)}</Text>;
    case 'array': return [];
    case 'object': return {};
  }
}

const leading = ['variant', 'size', 'tone', 'surface'];

function mix(block: number, axis: number) {
  let hash = Math.imul(block + 1, 0x9e3779b1) ^ Math.imul(axis + 1, 0x85ebca6b);
  hash = Math.imul(hash ^ (hash >>> 16), 0x7feb352d);
  hash = Math.imul(hash ^ (hash >>> 15), 0x846ca68b);
  return (hash ^ (hash >>> 16)) >>> 0;
}

/** Value indices per axis. Within the cap this is the full cartesian product. Past it,
 * every run of n consecutive samples walks all n values of an axis from a hashed offset
 * per axis and run: each value appears (when n <= cap) and axes do not move in lockstep. */
function combinations(lengths: readonly number[], cap: number): number[][] {
  const total = lengths.reduce((product, length) => product * length, 1);
  if (total <= cap) return Array.from({ length: total }, (_, index) => {
    let rest = index;
    return lengths.map(length => {
      const digit = rest % length;
      rest = Math.floor(rest / length);
      return digit;
    });
  });
  return Array.from({ length: cap }, (_, sample) => lengths.map((length, axis) =>
    (sample + mix(Math.floor(sample / length), axis) % length) % length));
}

function describe(name: string, value: unknown) {
  if (value === true) return name;
  if (value === false) return null;
  return `${name}=${String(value)}`;
}

export function variantsFor(props: readonly PropMeta[], fixture: GalleryFixture | undefined) {
  const fixed = fixture?.props ?? {};
  const omitted = new Set(fixture?.omit ?? []);
  const axes = new Map<string, readonly unknown[]>();
  for (const [name, values] of Object.entries(fixture?.axes ?? {})) axes.set(name, values);
  for (const prop of props) {
    if (axes.has(prop.name) || omitted.has(prop.name) || prop.name in fixed) continue;
    if (prop.kind === 'boolean') axes.set(prop.name, [false, true]);
    else if (prop.kind === 'union' && prop.values?.length) axes.set(prop.name, prop.values);
  }
  const baseFor = (media: boolean) => {
    const base: Record<string, unknown> = {};
    for (const prop of props) {
      if (prop.name in fixed || axes.has(prop.name)) continue;
      if (prop.required || prop.name === 'children') base[prop.name] = placeholder(prop, media);
    }
    return Object.assign(base, fixed);
  };
  const bases = { content: baseFor(false), media: baseFor(true) };
  const base = (chosen: Record<string, unknown>) => bases[stagedOnMedia({ ...fixed, ...chosen }) ? 'media' : 'content'];
  const rank = (name: string) => leading.includes(name) ? leading.indexOf(name) : leading.length;
  const entries = [...axes.entries()].sort(([left], [right]) => rank(left) - rank(right));
  const total = entries.reduce((product, [, values]) => product * values.length, 1);
  const generated = combinations(entries.map(([, values]) => values.length), fixture?.cap ?? defaultCap).map((digits, index) => {
    const chosen = Object.fromEntries(entries.map(([name, values], axis) => [name, values[digits[axis]]]));
    const label = entries.map(([name]) => describe(name, chosen[name])).filter(Boolean).join(' · ') || 'default';
    return { key: `generated-${index}`, label, props: { ...base(chosen), ...chosen } };
  });
  const authored = (fixture?.variants ?? []).map((variant, index) => ({ key: `fixture-${index}`,
    label: variant.name, props: { ...base(variant.props), ...variant.props } }));
  return { variants: [...generated, ...authored], total };
}
