// Colours come from the theme (packages/theme, resources/themes); a literal
// colour outside it is a token that does not exist yet.
const hex = /(?:^|[^\w&])#(?:[0-9a-fA-F]{8}|[0-9a-fA-F]{6}|[0-9a-fA-F]{3,4})(?!\w)/;
const colorFunction = /\b(?:rgba?|hsla?)\(\s*[\d.]/;
const named = new Set(['white', 'black', 'red', 'green', 'blue', 'gray', 'grey', 'yellow', 'orange', 'purple', 'pink', 'silver']);

function isColor(text) {
  return hex.test(text) || colorFunction.test(text) || named.has(text.trim().toLowerCase());
}

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Colours come from theme tokens, not literals' },
    schema: [],
    messages: { literal: 'Colour literal "{{text}}"; use a theme token.' },
  },
  create(context) {
    const check = (node, text) => {
      if (typeof text === 'string' && isColor(text)) context.report({ node, messageId: 'literal', data: { text: text.trim().slice(0, 40) } });
    };
    return {
      Literal(node) {
        const parent = node.parent?.type;
        if (parent === 'ImportDeclaration' || parent === 'ExportNamedDeclaration' || parent === 'ExportAllDeclaration' || parent === 'TSLiteralType') return;
        check(node, node.value);
      },
      TemplateElement(node) { check(node, node.value.cooked); },
    };
  },
};
