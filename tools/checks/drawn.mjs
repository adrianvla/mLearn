import path from 'node:path';
import { pathToFileURL } from 'node:url';
import ts from 'typescript';

const shaped = /^(?:to(?:Locale)?(?:Upper|Lower)Case|trim|slice|replace(?:All)?|toString)$/;
/** The value itself, also where only its letters were changed. */
const unshaped = node => ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression) && shaped.test(node.expression.name.text)
  ? unshaped(node.expression.expression) : node;
const members = type => type.isUnion() ? type.types : [type];
const nothing = ts.TypeFlags.Undefined | ts.TypeFlags.Null | ts.TypeFlags.BooleanLike;

/** Finds a value of an enum, such as the state of a job, that is drawn or said as it is. People read a text of the catalogue
 * for it: a map from each value to its phrase, which the compiler keeps complete. */
export function drawnValues(program, isOurs) {
  const checker = program.getTypeChecker();
  const found = [];
  const isSaid = type => !!type && members(type).some(part => part.getProperty('phrase'));
  const isEnum = type => {
    const values = members(type).filter(part => !(part.flags & nothing));
    return values.length > 1 && values.every(part => part.isStringLiteral() && /\p{L}{2}/u.test(part.value));
  };
  for (const file of program.getSourceFiles()) {
    if (file.isDeclarationFile || !isOurs(file.fileName)) continue;
    const visit = node => {
      if (ts.isExpression(node) && !ts.isStringLiteralLike(node) && !ts.isConditionalExpression(node)) {
        const isChild = ts.isJsxExpression(node.parent) && (ts.isJsxElement(node.parent.parent) || ts.isJsxFragment(node.parent.parent));
        if ((isChild || isSaid(checker.getContextualType(node))) && isEnum(checker.getTypeAtLocation(unshaped(node))))
          found.push({ file: file.fileName, line: file.getLineAndCharacterOfPosition(node.getStart()).line + 1, text: node.getText() });
      }
      ts.forEachChild(node, visit);
    };
    visit(file);
  }
  return found;
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const config = ts.getParsedCommandLineOfConfigFile('apps/client/tsconfig.json', {}, { ...ts.sys, onUnRecoverableConfigFileDiagnostic: problem => { throw new Error(String(problem.messageText)); } });
  const ours = ['apps', 'packages'].map(folder => path.resolve(folder) + path.sep);
  const found = drawnValues(ts.createProgram(config.fileNames, config.options), file => ours.some(folder => path.resolve(file).startsWith(folder)) && !file.includes('node_modules'));
  for (const { file, line, text } of new Map(found.map(one => [one.file + one.line, one])).values())
    console.error(`${path.relative('.', file)}:${line} ${text} is drawn as it is. Give each value a text, in a map from the value to its phrase.`);
  if (found.length) process.exitCode = 1;
  else console.log('No value of an enum is drawn as it is.');
}
