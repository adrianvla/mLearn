import ts from 'typescript';
import path from 'node:path';
const controls = new Set(['Pressable', 'Button', 'TouchableOpacity', 'TouchableHighlight', 'TouchableWithoutFeedback', 'TouchableNativeFeedback', 'TextInput', 'Switch']);
const typography = new Set(['fontFamily', 'fontSize', 'lineHeight', 'fontWeight']);
const persistence = ['expo-sqlite', '@react-native-async-storage/async-storage', 'expo-file-system', '@tauri-apps/plugin-fs'];
const appearanceFields = new Set(['writingMode', 'font', 'fontSize', 'lineHeight', 'letterSpacing']);
const documentTags = new Set(['div', 'span', 'figure', 'figcaption', 'img']);
const documentFlowTags = new Set(['section', 'header', 'figure', 'figcaption', 'img', 'canvas']);
const imageTags = new Set([...documentTags, 'canvas']);
const adornmentTags = new Set(['span', 'svg', 'path']);

export function checkSource(filename, source) {
  const file = filename.replaceAll('\\', '/');
  const owner = file.startsWith('packages/ui/');
  const feature = file.includes('/src/features/');
  const host = file.includes('/src/host/') || file.includes('/modules/');
  const bootstrap = file.includes('/src/bootstrap/');
  const documentCanvas = file === 'apps/client/src/features/reader/DocumentCanvas.tsx';
  const imageCanvas = file === 'apps/client/src/features/reader/ImageCanvas.tsx';
  const sourceCanvas = documentCanvas || imageCanvas;
  const documentFlow = file === 'packages/ui/src/InlineWordDocument.tsx';
  const adornment = file === 'packages/ui/src/LevelStars.web.tsx';
  const isolatedDocument = [
    'packages/ui/src/Document.tsx', 'packages/ui/src/InlineWordDocument.tsx',
    'packages/ui/src/InlineWordElement.web.tsx', 'packages/ui/src/InlineWord.types.ts',
    'packages/ui/src/readingSegments.ts', 'packages/ui/src/SourceImage.tsx',
    'packages/ui/src/LevelStars.web.tsx', 'packages/ui/src/LevelStars.types.ts',
  ].includes(file);
  const dom = sourceCanvas || documentFlow || adornment || file === 'apps/client/src/host/MediaPlayer.web.tsx'
    || file === 'packages/ui/src/InlineWordControl.web.tsx' || file === 'packages/ui/src/InlineWordElement.web.tsx'
    || file === 'packages/ui/src/SourceImage.tsx';
  const errors = [];
  const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, ts.ScriptKind.TSX);
  const approved = new Set();
  for (const node of ast.statements) {
    if (ts.isImportDeclaration(node) && ts.isStringLiteral(node.moduleSpecifier) && node.moduleSpecifier.text.startsWith('@mlearn/ui/')) {
      const bindings = node.importClause?.namedBindings;
      if (bindings && ts.isNamedImports(bindings)) for (const entry of bindings.elements) approved.add(entry.name.text);
    }
  }
  const fail = (node, message) => {
    const { line } = ast.getLineAndCharacterOfPosition(node.getStart(ast));
    errors.push(`${file}:${line + 1}: ${message}`);
  };
  const checkImport = (node, specifier) => {
    if (file === 'packages/theme/src/document.ts'
        || (file === 'packages/ui/src/primitives/DocumentSurface.ts' && specifier !== '@mlearn/theme/document'))
      fail(node, 'Document surfaces may consume only static document tokens.');
    if (isolatedDocument && !new Set(['react', '@mlearn/contracts', '@mlearn/texts', '@mlearn/texts/react', './InlineWord.types',
      './InlineWordDocument', './InlineWordElement.web', './readingSegments', './wordColor', './spokenWord', './levelFor', './SourceImage',
      './LevelStars.web', './LevelStars.types', './primitives/InteractionState', './primitives/DocumentSurface']).has(specifier)
      // The shape of its display data. The module itself needs the native runtime.
      && !(specifier === './primitives/Writing' && ts.isImportDeclaration(node) && node.importClause?.isTypeOnly))
      fail(node, 'Isolated document controls consume display data without booting a native theme registry.');
    if (sourceCanvas && specifier === '@mlearn/ui/inline-word')
      fail(node, 'Use the theme-free shared document entry inside the native DOM runtime.');
    if (sourceCanvas && (specifier.startsWith('@mlearn/runtime-client') || /(?:^|\/)(?:host|bootstrap)(?:\/|$)/.test(specifier))) fail(node, 'Document DOM receives display data, not runtime or host services.');
    if (!owner && (specifier.startsWith('@rn-primitives/') || specifier.startsWith('@expo/ui'))) fail(node, 'Use @mlearn/ui, not its underlying primitive library.');
    if (!host && (specifier.startsWith('@tauri-apps/') || specifier.includes('mlearn-native'))) fail(node, 'Native APIs belong in host adapters.');
    if (persistence.some((p) => specifier === p || specifier.startsWith(`${p}/`)) && !(file==='apps/client/src/host/createHost.native.ts' && specifier==='expo-file-system')) fail(node, 'Durable application storage belongs to Rust.');
    if (owner && /@mlearn\/runtime-client|\/features\/|\/host\//.test(specifier)) fail(node, 'UI primitives must not depend on application services.');
    if (!host && !bootstrap && /(?:^|\/)host\//.test(specifier)) fail(node, 'Inject runtime-client at bootstrap; do not import host implementation.');
    if (specifier.includes('/features/')) {
      const current = file.match(/\/features\/([^/]+)\//)?.[1];
      const target = specifier.match(/\/features\/([^/]+)(.*)$/);
      if (current && target && target[1] !== current && target[2] && target[2] !== '/index') fail(node, 'Cross-feature imports must use the public entry point.');
    }
    if (specifier.startsWith('.')) {
      const resolved = path.posix.normalize(path.posix.join(path.posix.dirname(file), specifier));
      const current = file.match(/\/features\/([^/]+)\//)?.[1];
      const target = resolved.match(/\/features\/([^/]+)\/(.+)/);
      if (current && target && target[1] !== current && target[2] !== 'index') fail(node, 'Cross-feature private import.');
    }
  };
  const visit = (node) => {
    if ((ts.isImportDeclaration(node) || ts.isExportDeclaration(node)) && node.moduleSpecifier && ts.isStringLiteral(node.moduleSpecifier)) {
      const specifier = node.moduleSpecifier.text;
      checkImport(node, specifier);
      if (!owner && specifier === 'react-native' && !(ts.isImportDeclaration(node) ? node.importClause?.isTypeOnly : node.isTypeOnly)) {
        const bindings = ts.isImportDeclaration(node) ? node.importClause?.namedBindings : node.exportClause;
        if (ts.isImportDeclaration(node) && node.importClause?.name) fail(node, 'Native default imports hide shared text/control bypasses; import named layout primitives.');
        if (bindings && (ts.isNamedImports(bindings) || ts.isNamedExports(bindings))) {
          for (const element of bindings.elements) if (!element.isTypeOnly && (controls.has((element.propertyName ?? element.name).text) || (element.propertyName ?? element.name).text === 'Text')) fail(element, 'Native text and interactive primitives belong in @mlearn/ui.');
        } else if (bindings || ts.isExportDeclaration(node)) fail(node, 'Namespace/wildcard native imports hide shared text/control bypasses; import named layout primitives.');
      }
    }
    if (ts.isCallExpression(node)) {
      const callee = node.expression.getText(ast);
      if ((node.expression.kind === ts.SyntaxKind.ImportKeyword || callee === 'require') && node.arguments[0] && ts.isStringLiteral(node.arguments[0])) {
        checkImport(node, node.arguments[0].text);
        if (!owner && node.arguments[0].text === 'react-native') fail(node, 'Use named native layout imports; dynamic native access bypasses shared text/control ownership.');
      }
      if (!dom && /(?:^|\.)createElement$/.test(callee) && node.arguments[0] && ts.isStringLiteral(node.arguments[0])) fail(node, 'DOM elements belong in the document renderer, not universal UI.');
      if ((sourceCanvas || documentFlow || adornment) && /(?:^|\.)createElement$/.test(callee) && node.arguments[0] && ts.isStringLiteral(node.arguments[0])
        && !(adornment ? adornmentTags.has(node.arguments[0].text) : imageCanvas ? imageTags.has(node.arguments[0].text) : documentCanvas
          ? documentTags.has(node.arguments[0].text) : documentFlowTags.has(node.arguments[0].text))) fail(node, 'Document markup does not replace shared semantic controls.');
    }
    if (feature && (ts.isPropertyAssignment(node) || ts.isShorthandPropertyAssignment(node))) {
      const name = ts.isComputedPropertyName(node.name) ? node.name.expression : node.name;
      if ((ts.isIdentifier(name) || ts.isStringLiteral(name)) && typography.has(name.text)) {
        const object = node.parent;
        const parent = object.parent;
        const acceptedAppearance = (file === 'apps/client/src/features/reader/ReaderScreen.tsx'
            && ts.isCallExpression(parent) && parent.expression.getText(ast) === 'changeAppearance'
            || file === 'apps/client/src/features/reader/ReaderChrome.tsx'
            && ts.isCallExpression(parent) && parent.expression.getText(ast) === 'onChange')
          && ts.isObjectLiteralExpression(object) && parent.arguments[0] === object
          && object.properties.every(property => ts.isPropertyAssignment(property)
            && (ts.isIdentifier(property.name) || ts.isStringLiteral(property.name))
            && appearanceFields.has(property.name.text));
        const imageStyle = imageCanvas && ts.isJsxExpression(parent) && ts.isJsxAttribute(parent.parent)
          && parent.parent.name.getText(ast) === 'style' ? parent.parent.parent.parent : null;
        const sourceRegion = imageStyle && (ts.isJsxOpeningElement(imageStyle) || ts.isJsxSelfClosingElement(imageStyle))
          && imageStyle.attributes.properties.some(attribute => ts.isJsxAttribute(attribute)
            && attribute.name.getText(ast) === 'data-ocr-region');
        const measuredSourceSize = imageCanvas && name.text === 'fontSize' && ts.isReturnStatement(parent)
          && ts.isBlock(parent.parent) && ts.isFunctionDeclaration(parent.parent.parent)
          && parent.parent.parent.name?.text === 'textStyle';
        const acceptedImageGeometry = measuredSourceSize || imageStyle && ts.isPropertyAssignment(node)
          && (name.text === 'fontFamily' && node.initializer.getText(ast) === 'display.writing.theme'
            || name.text === 'lineHeight' && node.initializer.getText(ast) === '1' && sourceRegion);
        if (!acceptedAppearance && !acceptedImageGeometry)
          fail(node, 'Feature typography belongs in shared theme/Text roles.');
      }
      if ((ts.isIdentifier(name) || ts.isStringLiteral(name)) && name.text === 'unstable_useExpoModulesBridge'
        && (!ts.isPropertyAssignment(node) || node.initializer.kind !== ts.SyntaxKind.FalseKeyword)) fail(node, 'Document native scripting bridge must remain disabled.');
    }
    if (ts.isJsxOpeningElement(node) || ts.isJsxSelfClosingElement(node)) {
      const name = node.tagName.getText(ast);
      if (!dom && /^[a-z]/.test(name)) fail(node, 'Universal UI uses React Native primitives, not raw HTML.');
      if ((sourceCanvas || documentFlow || adornment) && /^[a-z]/.test(name)) {
        if (!(adornment ? adornmentTags.has(name) : imageCanvas ? imageTags.has(name) : documentCanvas ? documentTags.has(name) : documentFlowTags.has(name))) fail(node, 'Document markup does not replace shared semantic controls.');
        for (const attribute of node.attributes.properties) {
          const sourceGesture = imageCanvas && name === 'div' && ts.isJsxAttribute(attribute)
            && attribute.name.getText(ast) === 'onPointerDown'
            && node.attributes.properties.some(item => ts.isJsxAttribute(item) && item.name.getText(ast) === 'data-source-image');
          if (ts.isJsxAttribute(attribute) && /^(?:onClick|onDoubleClick|onPointerDown|onMouseDown|onTouchStart)$/.test(attribute.name.getText(ast))
            && !sourceGesture) fail(attribute, 'Document activation belongs to the shared inline control.');
          if (ts.isJsxAttribute(attribute) && attribute.name.getText(ast) === 'role' && attribute.initializer
            && ts.isStringLiteral(attribute.initializer) && /^(?:button|link|checkbox|radio|switch|tab|combobox|menuitem)$/.test(attribute.initializer.text)) fail(attribute, 'Document controls belong to the shared semantic owner.');
        }
      }
      if (!owner && !approved.has(name) && controls.has(name.split('.').at(-1))) fail(node, 'Use the shared semantic control.');
      if (!owner && !dom && /^(?:View|Text|.*\.(?:View|Text))$/.test(name)) {
        for (const attribute of node.attributes.properties) if (ts.isJsxAttribute(attribute) && /^(onPress|onClick|onResponder|onStartShouldSetResponder)/.test(attribute.name.getText(ast))) fail(attribute, 'Do not turn static text/layout into an ad hoc control.');
      }
    }
    if ((ts.isPropertyAccessExpression(node) || ts.isElementAccessExpression(node)) && /\b(?:localStorage|sessionStorage)\b/.test(node.expression.getText(ast))) fail(node, 'Renderer persistence is not the application authority.');
    ts.forEachChild(node, visit);
  };
  visit(ast);
  return errors;
}

const seen = /^(?:children|label|title|why|text|caption|placeholder|description|message|hint|detail|heading|tooltip|notice|note|progress|meta|empty|accessibility(?:Label|Hint)|aria-label|\w+(?:Label|Hint|Title|Message))$/;
const unseen = /^(?:testID|key|id|nativeID|style|className|variant|tone|size|icon|role|href|pathname|d|backgroundImage)$/;
const isWord = text => /\p{L}{2}/u.test(text);
const isSentence = text => /^\p{Lu}\p{Ll}/u.test(text) || /\p{L}{2,}[,;:]? \p{L}{2,}/u.test(text);

/** What still stands outside the catalogue of packages/texts: texts in JSX, texts in strings, and values written by the
 * system's own formats. Logs, thrown errors, comparisons, types, styles, ids and the developer folder are no texts of the interface. */
export function countTexts(filename, source) {
  const file = filename.replaceAll('\\', '/');
  const count = { jsx: 0, strings: 0, formats: 0 };
  if (file.includes('/developer/')) return count;
  const interfaceText = /^(?:apps\/client|packages\/ui|packages\/runtime-client)\//.test(file);
  const ast = ts.createSourceFile(file, source, ts.ScriptTarget.Latest, true, file.endsWith('.ts') ? ts.ScriptKind.TS : ts.ScriptKind.TSX);
  const nameOf = node => node.name?.getText(ast).replace(/^['"]|['"]$/g, '') ?? '';
  /** `true`: a place that is shown. `false`: one that is not. `undefined`: the text has to say it itself. */
  const isShown = node => {
    for (let child = node, up = node.parent; up; child = up, up = up.parent) {
      if (ts.isParenthesizedExpression(up) || ts.isAsExpression(up) || ts.isSatisfiesExpression(up) || ts.isJsxExpression(up) || ts.isTemplateSpan(up) || ts.isTemplateExpression(up)) continue;
      if (ts.isConditionalExpression(up)) { if (up.condition === child) return false; continue; }
      if (ts.isBinaryExpression(up)) {
        if (/^(?:[=!]==?|[<>]=?|in)$/.test(up.operatorToken.getText(ast))) return false;
        continue;
      }
      if (ts.isJsxAttribute(up) || ts.isPropertyAssignment(up)) return up.name === child || unseen.test(nameOf(up)) ? false : seen.test(nameOf(up)) || undefined;
      if (ts.isJsxElement(up) || ts.isJsxFragment(up)) return true;
      if (ts.isExpressionStatement(up) || ts.isCaseClause(up) || ts.isElementAccessExpression(up) || ts.isTypeNode(up) || ts.isImportDeclaration(up) || ts.isExportDeclaration(up)) return false;
      if (ts.isNewExpression(up) && /(?:Error|^Directory|^File)$/.test(up.expression.getText(ast))) return false;
      if (ts.isThrowStatement(up.parent)) return false;
      if (ts.isCallExpression(up)) return /^console\.|^StyleSheet\.|(?:^|\.)(?:text|prompt|require\w*|closest|matchMedia|test|match|startsWith|endsWith|includes|split|join|getItem|addEventListener|querySelector)$/.test(up.expression.getText(ast)) || up.expression.kind === ts.SyntaxKind.ImportKeyword ? false : undefined;
      return undefined;
    }
    return undefined;
  };
  const inStyles = node => { for (let up = node.parent; up; up = up.parent) if (ts.isCallExpression(up) && up.expression.getText(ast) === 'StyleSheet.create' || ts.isJsxAttribute(up) && nameOf(up) === 'style') return true; return false; };
  const visit = node => {
    if (file !== 'packages/texts/src/format.ts' && ts.isPropertyAccessExpression(node)
      && (node.expression.getText(ast) === 'Intl' && node.name.text !== 'Locale' && !ts.isTypeNode(node.parent) || /^toLocale(?:Date|Time)?String$/.test(node.name.text))) count.formats += 1;
    if (interfaceText) {
      if (ts.isJsxText(node) && /\p{L}/u.test(node.text)) count.jsx += 1;
      if ((ts.isStringLiteralLike(node) || ts.isTemplateExpression(node)) && !ts.isTemplateSpan(node.parent)) {
        const words = ts.isTemplateExpression(node) ? [node.head.text, ...node.templateSpans.map(span => span.literal.text)].join(' x ') : node.text;
        const shown = isWord(words.replaceAll(' x ', ' ')) ? isShown(node) : false;
        if ((shown || shown === undefined && isSentence(words)) && !inStyles(node)) count.strings += 1;
      }
    }
    ts.forEachChild(node, visit);
  };
  visit(ast);
  return count;
}

/** The count may only fall, and every fall is kept: a text that comes back would otherwise go unseen. */
export function textsRatchet(found, kept) {
  return Object.keys(kept).flatMap(kind => found[kind] > kept[kind]
    ? [`${found[kind]} ${kind} outside the text catalogue, ${kept[kind]} were left. Give the new text a key in packages/texts/catalogue/en.json.`]
    : found[kind] < kept[kind] ? [`Only ${found[kind]} ${kind} are left outside the text catalogue. Keep it: node tools/checks/architecture.mjs --keep`] : []);
}
