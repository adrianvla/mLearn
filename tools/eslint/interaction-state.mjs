// A component may not keep its own hover/press/focus state: a handler such as
// onHoverIn that calls a useState setter is reported. Interaction state comes
// from useInteractionState (packages/ui/src/primitives), which the gallery can force.
const interactionHandlers = new Set(['onHoverIn', 'onHoverOut', 'onPressIn', 'onPressOut', 'onFocus', 'onBlur',
  'onPointerEnter', 'onPointerLeave', 'onMouseEnter', 'onMouseLeave']);

function isUseState(callee) {
  return callee?.type === 'Identifier' ? callee.name === 'useState'
    : callee?.type === 'MemberExpression' && callee.property.type === 'Identifier' && callee.property.name === 'useState';
}

function calledSetter(node, setters) {
  if (!node || typeof node.type !== 'string') return null;
  if (node.type === 'CallExpression' && node.callee.type === 'Identifier' && setters.has(node.callee.name)) return node.callee.name;
  for (const [key, value] of Object.entries(node)) {
    if (key === 'parent') continue;
    for (const child of Array.isArray(value) ? value : [value]) {
      if (child && typeof child === 'object' && typeof child.type === 'string') {
        const found = calledSetter(child, setters);
        if (found) return found;
      }
    }
  }
  return null;
}

export default {
  meta: {
    type: 'problem',
    docs: { description: 'Interaction state comes from useInteractionState, not component-local handlers' },
    schema: [],
    messages: {
      ownState: '{{handler}} sets component state with {{setter}}; take hover, press and focus from useInteractionState().',
    },
  },
  create(context) {
    const setters = new Set();
    const candidates = [];
    const handlerName = node => node.type === 'JSXAttribute' ? node.name.type === 'JSXIdentifier' && node.name.name
      : !node.computed && (node.key.type === 'Identifier' ? node.key.name : node.key.type === 'Literal' && node.key.value);
    const candidate = (node, value) => {
      const handler = handlerName(node);
      if (handler && interactionHandlers.has(handler) && value) candidates.push({ node, handler, value });
    };
    return {
      VariableDeclarator(node) {
        if (node.id.type === 'ArrayPattern' && node.init?.type === 'CallExpression' && isUseState(node.init.callee)) {
          const setter = node.id.elements[1];
          if (setter?.type === 'Identifier') setters.add(setter.name);
        }
      },
      JSXAttribute(node) {
        if (node.value?.type === 'JSXExpressionContainer') candidate(node, node.value.expression);
      },
      Property(node) { candidate(node, node.value); },
      'Program:exit'() {
        for (const { node, handler, value } of candidates) {
          let body = value;
          // A handler passed by name: follow it to the local function it names.
          if (value.type === 'Identifier' && !setters.has(value.name)) {
            const variable = context.sourceCode.getScope(value).references.find(reference => reference.identifier === value)?.resolved;
            const definition = variable?.defs[0]?.node;
            body = definition?.type === 'VariableDeclarator' ? definition.init : definition;
          }
          const setter = value.type === 'Identifier' && setters.has(value.name) ? value.name : calledSetter(body, setters);
          if (setter) context.report({ node, messageId: 'ownState', data: { handler, setter } });
        }
      },
    };
  },
};
