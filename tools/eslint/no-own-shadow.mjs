// Shadows belong to the theme and the primitives that apply it; a component
// with its own shadow value is an elevation token that does not exist yet.
const shadowKeys = new Set(['boxShadow', 'textShadow', 'shadowColor', 'shadowOpacity', 'shadowRadius', 'shadowOffset',
  'textShadowColor', 'textShadowRadius', 'textShadowOffset', 'elevation']);

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Shadows come from the theme and primitives' },
    schema: [],
    messages: {
      property: '{{name}} outside the theme/primitives; use a shared elevation.',
      dropShadow: 'drop-shadow() outside the theme/primitives; use a shared elevation.',
    },
  },
  create(context) {
    const keyName = node => node.computed ? null
      : node.key.type === 'Identifier' ? node.key.name : node.key.type === 'Literal' ? String(node.key.value) : null;
    const dropShadow = (node, text) => {
      if (typeof text === 'string' && text.includes('drop-shadow(')) context.report({ node, messageId: 'dropShadow' });
    };
    return {
      Property(node) {
        const name = keyName(node);
        if (name && shadowKeys.has(name)) context.report({ node: node.key, messageId: 'property', data: { name } });
      },
      Literal(node) { dropShadow(node, node.value); },
      TemplateElement(node) { dropShadow(node, node.value.cooked); },
    };
  },
};
