import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import { fileURLToPath } from 'node:url';

const digest = 'fe83275c58cf20ed99375940eb02e5978d5d77d451ddee120e2338c74cad3d13';
const changes = [
  [`import { CSSState } from './css';
`, `import { UnistyleDependency } from '../specs/NativePlatform';
import { CSSState } from './css';
`],
  [`    const dependencies = Object.values(createdStylesheet).flatMap(value => extractUnistyleDependencies(value));
`, `    const dependencies = Object.values(createdStylesheet).flatMap(value => extractUnistyleDependencies(value));
    if (Object.values(createdStylesheet).some(value => typeof value === 'function')) dependencies.push(UnistyleDependency.Theme);
`],
];

// Unistyles 3.5.2 computes a stylesheet once, when its module loads, and again after a theme change only if it knows that
// the sheet uses the theme. Of a style that is a function it learns that when the style is first drawn. A control that is
// first drawn after the change therefore kept the colours of the theme before it: light ink on a dark page.
// Remove when upstream refreshes such sheets and the browser test of a control drawn after the theme passes without it.
export function patchThemeRefresh(version, source) {
  if (version !== '3.5.2') throw new Error(`Revalidate the theme refresh repair for ${version}`);
  const upstream = changes.reduce((text, [before, after]) => text.replace(after, before), source);
  if (createHash('sha256').update(upstream).digest('hex') !== digest) throw new Error('Unexpected Unistyles source; revalidate the theme refresh repair');
  const patched = changes.reduce((text, [before, after]) => text.replace(before, after), upstream);
  if (source !== upstream && source !== patched) throw new Error('Partially patched Unistyles source');
  return patched;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === resolve(process.argv[1])) {
  const dependency = new URL('../node_modules/react-native-unistyles/', import.meta.url);
  const { version } = JSON.parse(readFileSync(new URL('package.json', dependency), 'utf8'));
  const target = new URL('lib/module/web/registry.js', dependency);
  const source = readFileSync(target, 'utf8');
  const patched = patchThemeRefresh(version, source);
  if (patched !== source) writeFileSync(target, patched);
}
