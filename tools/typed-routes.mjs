#!/usr/bin/env node
// Generates apps/client/.expo/types/router.d.ts with the same typed-routes
// generator Expo's dev server runs, so `npm run typecheck` works on a fresh
// checkout without ever starting the dev server. No dependencies beyond what
// Expo already ships in node_modules.
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..');
const clientRoot = path.join(repoRoot, 'apps', 'client');
const appRoot = path.join(clientRoot, 'src', 'app');

// Expo keeps the generator inside @expo/cli's own node_modules; a hoisted
// install puts it at the top level instead.
const candidates = [
  path.join(repoRoot, 'node_modules', '@expo', 'cli', 'node_modules', '@expo', 'router-server', 'build', 'typed-routes'),
  path.join(repoRoot, 'node_modules', '@expo', 'router-server', 'build', 'typed-routes'),
];
const typed = candidates.find((dir) => existsSync(dir));
if (!typed) {
  throw new Error(`typed-routes generator not found in node_modules (looked in: ${candidates.join(', ')})`);
}

const generatorRequire = createRequire(path.join(typed, 'index.js'));
const { requireContext } = generatorRequire('expo-router/internal/testing');
const { EXPO_ROUTER_CTX_IGNORE } = generatorRequire('expo-router/_ctx-shared');
const { getTypedRoutesDeclarationFile } = generatorRequire(path.join(typed, 'generate'));

process.env.EXPO_ROUTER_APP_ROOT = appRoot;
process.chdir(clientRoot);
const declaration = getTypedRoutesDeclarationFile(
  requireContext(process.env.EXPO_ROUTER_APP_ROOT, true, EXPO_ROUTER_CTX_IGNORE),
  {},
);
if (!declaration) throw new Error('no typed routes generated');

const outFile = path.join(clientRoot, '.expo', 'types', 'router.d.ts');
mkdirSync(path.dirname(outFile), { recursive: true });
writeFileSync(outFile, declaration);
console.log(`typed routes written: ${path.relative(repoRoot, outFile)}`);
