// Surface material (fill, outline, corner radius, backdrop) belongs to the theme's surface roles,
// applied through `surface()` in packages/ui/src/primitives. A component that sets its own is a
// second owner of a material. Clearing a surface ('transparent', 'none', 0) is not a material, and a value
// read from `theme.surfaceRoles` (passing a role on to a renderer) is the role.
const surfaceKeys = new Set(['background', 'backgroundColor', 'backgroundImage', 'border', 'borderStyle',
  'borderColor', 'borderTopColor', 'borderBottomColor', 'borderLeftColor', 'borderRightColor',
  'borderWidth', 'borderTopWidth', 'borderBottomWidth', 'borderLeftWidth', 'borderRightWidth',
  'borderRadius', 'borderTopLeftRadius', 'borderTopRightRadius', 'borderBottomLeftRadius', 'borderBottomRightRadius',
  'backdropFilter', 'WebkitBackdropFilter']);
const cleared = new Set(['transparent', 'none', 0]);

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Surface material comes from a theme surface role' },
    schema: [],
    messages: { property: '{{name}} outside the theme/primitives; request a surface role with surface() or divider().' },
  },
  create(context) {
    const keyName = node => node.computed ? null
      : node.key.type === 'Identifier' ? node.key.name : node.key.type === 'Literal' ? String(node.key.value) : null;
    const clears = value => value.type === 'Literal' && (value.value === null || cleared.has(value.value))
      || value.type === 'Identifier' && value.name === 'undefined';
    const readsRole = value => {
      for (let node = value; node.type === 'MemberExpression'; node = node.object) {
        if (!node.computed && node.property.type === 'Identifier' && node.property.name === 'surfaceRoles') return true;
      }
      return false;
    };
    return {
      Property(node) {
        const name = keyName(node);
        if (name && surfaceKeys.has(name) && !clears(node.value) && !readsRole(node.value)) context.report({ node: node.key, messageId: 'property', data: { name } });
      },
    };
  },
};
