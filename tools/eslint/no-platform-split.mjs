// Platform differences live in packages/ui/src/primitives (presentation) and
// apps/client/src/host (native and desktop APIs); everything else is cross-platform.
const suffixed = /\.(web|native|ios|android)\.[cm]?[jt]sx?$/;

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Platform branches only in primitives and host' },
    schema: [],
    messages: {
      branch: 'Platform.{{name}} outside primitives/host; move the platform difference into a primitive or host adapter.',
      file: 'Platform-suffixed file (.{{platform}}) outside primitives/host.',
    },
  },
  create(context) {
    return {
      Program(node) {
        const match = context.filename.match(suffixed);
        if (match) context.report({ node, loc: { line: 1, column: 0 }, messageId: 'file', data: { platform: match[1] } });
      },
      MemberExpression(node) {
        if (!node.computed && node.object.type === 'Identifier' && node.object.name === 'Platform'
          && node.property.type === 'Identifier' && (node.property.name === 'OS' || node.property.name === 'select'))
          context.report({ node, messageId: 'branch', data: { name: node.property.name } });
      },
    };
  },
};
