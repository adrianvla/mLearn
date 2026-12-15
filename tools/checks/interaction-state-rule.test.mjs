import assert from 'node:assert/strict';
import { describe, it } from 'node:test';
import { ESLint, RuleTester } from 'eslint';
import tsParser from '@typescript-eslint/parser';
import rule from '../eslint/interaction-state.mjs';

RuleTester.describe = describe;
RuleTester.it = it;
RuleTester.itOnly = it.only;
const tester = new RuleTester({ languageOptions: { parser: tsParser, parserOptions: { ecmaFeatures: { jsx: true } } } });
const ownState = handler => ({ messageId: 'ownState', data: { handler, setter: handler.includes('Hover') || handler.includes('Pointer') ? 'setHovered' : 'setFocused' } });

tester.run('interaction-state', rule, {
  valid: [
    `function Row() { const interaction = useInteractionState(); return <Pressable {...interaction.handlers} />; }`,
    `function Row({ onHoverIn }) { const interaction = useInteractionState();
      return <Pressable onHoverIn={event => { interaction.handlers.onHoverIn(); onHoverIn?.(event); }} />; }`,
    `function Field({ onFocus }) { return <TextInput onFocus={event => onFocus?.(event)} />; }`,
    `function Toggle() { const [open, setOpen] = useState(false); return <Button onPress={() => setOpen(!open)} />; }`,
  ],
  invalid: [
    { code: `function Row() { const [hovered, setHovered] = useState(false);
        return <Pressable onHoverIn={() => setHovered(true)} style={hovered ? a : b} />; }`, errors: [ownState('onHoverIn')] },
    { code: `function Panel() { const [focused, setFocused] = React.useState(false);
        const focus = { onFocus: () => setFocused(true), onBlur: () => setFocused(false) }; return <View {...focus} />; }`,
      errors: [ownState('onFocus'), ownState('onBlur')] },
    { code: `function Cover() { const [hovered, setHovered] = useState(false); const enter = () => setHovered(true);
        return <button onPointerEnter={enter} />; }`, errors: [ownState('onPointerEnter')] },
    { code: `function Range() { const [focused, setFocused] = useState(false); return <input onBlur={setFocused} />; }`,
      errors: [ownState('onBlur')] },
  ],
});

describe('interaction-state scope', () => {
  const eslint = new ESLint({ cwd: new URL('../..', import.meta.url).pathname });
  const level = async file => (await eslint.calculateConfigForFile(file))?.rules?.['mlearn/interaction-state']?.[0];
  it('applies to components in the UI package and the app', async () => {
    assert.equal(await level('packages/ui/src/Button.tsx'), 2);
    assert.equal(await level('apps/client/src/host/MediaPlayer.web.tsx'), 2);
  });
  it('exempts the interaction primitives that own the state', async () => {
    assert.equal(await level('packages/ui/src/primitives/InteractionState.tsx'), undefined);
  });
});
