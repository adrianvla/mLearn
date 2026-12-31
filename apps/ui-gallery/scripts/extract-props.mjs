// Reads every module in @mlearn/ui's exports map with the TypeScript checker and
// writes src/generated/props.json: each exported component, its own props
// (union literals, booleans, and the kind of every required prop) and whether it
// owns interaction states. `--watch` rewrites the file when the package changes.
import { Node, Project, ts } from 'ts-morph';
import { existsSync, mkdirSync, readFileSync, watch, writeFileSync } from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const gallery = fileURLToPath(new URL('..', import.meta.url));
const uiRoot = path.resolve(gallery, '../../packages/ui');
const uiSource = path.join(uiRoot, 'src');
const output = path.join(gallery, 'src/generated/props.json');
// Shared with src/catalog.ts: components are capitalised and not CONSTANT_CASE.
const componentName = /^[A-Z](?=[A-Za-z0-9]*[a-z])[A-Za-z0-9]*$/;
// Primitive triggers and items render their asChild control, so they are not interaction owners.
const ownInteraction = /\b(Pressable|TextInput|onHoverIn|onPressIn|onPointerEnter)\b/;
const typeFlags = ts.TypeFormatFlags.NoTruncation | ts.TypeFormatFlags.UseAliasDefinedOutsideCurrentScope;

const project = new Project({ tsConfigFilePath: path.join(gallery, 'tsconfig.json'), skipAddingFilesFromTsConfig: true });

function classify(type, at) {
  const alias = type.getAliasSymbol()?.getName();
  const text = type.getText(at, typeFlags);
  if (alias === 'ReactNode' || /\bReactNode\b/.test(text)) return { kind: 'node' };
  const members = type.isUnion() ? type.getUnionTypes() : [type];
  const nullable = members.some(member => member.isNull());
  const present = members.filter(member => !member.isUndefined() && !member.isNull());
  // A text for the screen: a phrase of the catalogue, or words.
  if (present.some(member => member.isString()) && present.every(member => member.isString() || member.getProperty('phrase'))) return { kind: 'string', nullable };
  const literals = present.filter(member => member.isStringLiteral() || member.isNumberLiteral() || member.isBooleanLiteral());
  if (present.length > 0 && literals.length === present.length) {
    const values = literals.map(member => member.isBooleanLiteral() ? member.getText() === 'true' : member.getLiteralValue());
    const booleanOnly = values.length === 2 && values.every(value => typeof value === 'boolean');
    return booleanOnly ? { kind: 'boolean', nullable } : { kind: 'union', values, nullable };
  }
  const [only] = present;
  if (present.length !== 1) return { kind: present.every(member => member.isString()) ? 'string' : 'object', nullable };
  if (only.isString()) return { kind: 'string', nullable };
  if (only.isNumber()) return { kind: 'number', nullable };
  if (only.isBoolean()) return { kind: 'boolean', nullable };
  if (only.getCallSignatures().length > 0) return { kind: 'function', nullable };
  if (/\bReactElement\b|\bJSX\.Element\b/.test(text)) return { kind: 'element', nullable };
  if (only.isArray() || only.isTuple() || /^readonly .+\[\]$/.test(text)) return { kind: 'array', nullable };
  return { kind: 'object', nullable };
}

function describeProps(signature, at) {
  const [parameter] = signature.getParameters();
  if (!parameter) return [];
  const propsType = parameter.getTypeAtLocation(at);
  return propsType.getProperties().flatMap(symbol => {
    const declaration = symbol.getDeclarations()[0];
    const origin = declaration?.getSourceFile().getFilePath() ?? '';
    // Inherited platform props (Pressable, View, TextInput) are not this component's
    // surface; children count only when declared here or through PropsWithChildren.
    const ownChildren = symbol.getName() === 'children' && origin.includes('/@types/react/');
    if (!ownChildren && !origin.startsWith(uiSource)) return [];
    const type = symbol.getTypeAtLocation(at);
    const text = type.getText(at, typeFlags);
    return [{ name: symbol.getName(), required: !symbol.isOptional(), ...classify(type, at),
      type: text.length > 160 ? `${text.slice(0, 157)}...` : text }];
  }).sort((left, right) => left.name.localeCompare(right.name));
}

function extract() {
  const manifest = JSON.parse(readFileSync(path.join(uiRoot, 'package.json'), 'utf8'));
  const modules = {};
  const hookUsers = new Set();
  const pending = [];
  for (const [subpath, target] of Object.entries(manifest.exports).sort(([left], [right]) => left.localeCompare(right))) {
    const file = path.join(uiRoot, target);
    const source = project.getSourceFile(file) ?? project.addSourceFileAtPath(file);
    const components = {};
    for (const [name, [declaration]] of source.getExportedDeclarations()) {
      if (!componentName.test(name) || !declaration) continue;
      // The type of a function is not a component.
      if (Node.isTypeAliasDeclaration(declaration)) continue;
      const type = declaration.getType();
      // React 19 contexts are callable providers; they are not gallery components.
      if (type.getProperty('Consumer')) continue;
      const [signature] = type.getCallSignatures();
      if (!signature) continue;
      const body = declaration.getText();
      if (/\buseInteractionState\(/.test(body)) hookUsers.add(name);
      components[name] = { props: describeProps(signature, declaration), body };
      pending.push(components[name]);
    }
    modules[`@mlearn/ui/${subpath.slice(2)}`] = { file: `./${path.basename(target)}`, components };
  }
  const composes = new RegExp(`<(${[...hookUsers].join('|') || '$^'})\\b`);
  for (const component of pending) {
    const { body } = component;
    delete component.body;
    component.interaction = /\buseInteractionState\(/.test(body) ? 'hook'
      : ownInteraction.test(body) ? 'own' : composes.test(body) ? 'composed' : 'none';
  }
  return { modules };
}

function emit() {
  const started = Date.now();
  const next = `${JSON.stringify(extract(), null, 2)}\n`;
  const previous = existsSync(output) ? readFileSync(output, 'utf8') : '';
  if (next === previous) return;
  mkdirSync(path.dirname(output), { recursive: true });
  writeFileSync(output, next);
  console.log(`[ui-gallery] props.json updated in ${Date.now() - started} ms`);
}

emit();
if (process.argv.includes('--watch')) {
  let queued = null;
  const refresh = () => {
    queued = null;
    for (const file of project.getSourceFiles()) {
      if (file.getFilePath().startsWith(uiRoot)) file.refreshFromFileSystemSync();
    }
    try { emit(); } catch (error) { console.error('[ui-gallery] prop extraction failed:', error); }
  };
  const schedule = () => { if (queued) clearTimeout(queued); queued = setTimeout(refresh, 150); };
  watch(uiSource, schedule);
  watch(path.join(uiRoot, 'package.json'), schedule);
  console.log('[ui-gallery] watching @mlearn/ui for prop changes');
}
