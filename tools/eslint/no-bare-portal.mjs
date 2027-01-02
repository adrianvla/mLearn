// On a phone a portal draws beside the page, and what the page said about its words does not arrive there.
export default {
  meta: {
    type: 'problem',
    docs: { description: 'What a page opens over itself goes through PagePortal' },
    schema: [],
    messages: { bare: 'This portal loses what the page says on a phone; use PagePortal of={…} (packages/ui/src/primitives/PagePortal.tsx).' },
  },
  create: context => ({
    JSXOpeningElement({ name }) {
      const last = name.type === 'JSXMemberExpression' ? name.property : name;
      if (last.type === 'JSXIdentifier' && last.name === 'Portal') context.report({ node: name, messageId: 'bare' });
    },
  }),
};
