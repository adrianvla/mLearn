/// <reference types="node" />
import test from 'node:test';
import assert from 'node:assert/strict';
import { builtInThemes, initialTheme, resolveTheme } from '../../packages/theme/src/theme';
import { contrast, parseHex } from '../../packages/ui/src/primitives/Contrast';
import type { InteractionState } from '../../packages/ui/src/primitives/InteractionState';
import {
  chainHandlers, compose, interactionFeedback, interactionFlags, pressMotion, tooltipContent, type StyleFragment,
} from '../../packages/ui/src/primitives/StylePart';
import { surfaceInteraction, surfaceState, stateInk, pill } from '../../packages/ui/src/primitives/Surface';

const theme = resolveTheme(initialTheme);
const flagNames: readonly (keyof InteractionState)[] = ['hovered', 'pressed', 'focused', 'disabled'];
const everyState: readonly InteractionState[] = Array.from({ length: 16 }, (_, bits) => ({
  hovered: (bits & 1) !== 0, pressed: (bits & 2) !== 0, focused: (bits & 4) !== 0, disabled: (bits & 8) !== 0,
}));
const label = (state: InteractionState) => flagNames.filter(flag => state[flag]).join('+') || 'idle';
const keys = (style: StyleFragment) => {
  const { _web, ...rest } = style;
  return [...Object.keys(rest), ...Object.keys(_web ?? {}).map(key => `_web.${key}`)];
};

test('the precedence order lists every interaction flag exactly once', () => {
  assert.deepEqual([...interactionFlags].sort(), [...flagNames].sort());
  assert.deepEqual(interactionFlags, ['hovered', 'pressed', 'focused', 'disabled']);
});

test('feedback draws the focus ring only while an enabled control is focused and fades every disabled control', () => {
  const ring = { outlineWidth: 2, outlineStyle: 'solid', outlineColor: theme.colors.accent, outlineOffset: 2 };
  for (const state of everyState) {
    const expected = {
      ...(state.disabled ? { opacity: 0.5 } : {}),
      ...(state.focused && !state.disabled ? { _web: ring } : {}),
    };
    assert.deepEqual(interactionFeedback(theme, state).style, expected, label(state));
  }
});

test('press motion follows the pressed flag in every state, a forced disabled press included', () => {
  for (const state of everyState) {
    assert.deepEqual(pressMotion(state).style, state.pressed ? { transform: [{ scale: 0.98 }] } : {}, label(state));
  }
  assert.deepEqual(pressMotion({ hovered: false, pressed: true, focused: false, disabled: false }, 0.99).style,
    { transform: [{ scale: 0.99 }] });
});

test('the surface style part shows the role or pill hover while hovered or pressed, a press with no hover included', () => {
  const pressed = { _web: { filter: theme.pressed.filter, boxShadow: theme.pressed.shadow } };
  const expected = (state: InteractionState, hover: StyleFragment): StyleFragment => {
    // A touch press, or a forced Pressed in the gallery, has no hover: it still needs a surface.
    if (state.pressed) return { ...hover, _web: { ...hover._web, ...pressed._web } };
    return state.hovered && !state.disabled ? hover : {};
  };
  for (const state of everyState) {
    assert.deepEqual(surfaceInteraction(theme, state, { role: 'control' }).style,
      expected(state, surfaceState(theme, 'control', 'hover')), `control ${label(state)}`);
    assert.deepEqual(surfaceInteraction(theme, state, { pill: { tone: 'positive', palette: 'media' } }).style,
      expected(state, pill(theme, { tone: 'positive', palette: 'media', hovered: true })), `pill ${label(state)}`);
  }
});

test('a hovered tinted pill drops its rest sheen, so the hover fill is what shows', () => {
  // The sheen is a gradient image painted over the fill: a hover that changes only the fill stays invisible.
  for (const document of builtInThemes) {
    const resolved = resolveTheme(document);
    for (const palette of ['content', 'media'] as const) {
      for (const tone of ['neutral', 'info', 'positive', 'negative', 'warning'] as const) {
        const rest = pill(resolved, { tone, palette });
        const hover = pill(resolved, { tone, palette, hovered: true });
        const where = `${document.name} ${palette} ${tone}`;
        assert.match(String(rest._web?.backgroundImage), /gradient/, where);
        assert.equal(hover._web?.backgroundImage, 'none', where);
      }
    }
  }
});

test('a dimmed media card reads at 4.5:1 once hovered, over the darkest and the brightest frame', () => {
  const dark = resolveTheme(builtInThemes.find(document => document.id !== initialTheme.id) ?? initialTheme);
  for (const resolved of [theme, dark]) {
    const fill = surfaceState(resolved, 'overlay', 'hover', true).backgroundColor;
    const rgb = parseHex(fill);
    assert.ok(fill && rgb, 'the overlay role defines a hover fill');
    const alpha = Number.parseInt(fill.slice(7, 9) || 'FF', 16) / 255;
    for (const frame of [0, 255]) {
      const shown = rgb.map(channel => channel * alpha + frame * (1 - alpha));
      for (const ink of [resolved.media.text, resolved.media.muted]) {
        assert.ok(contrast(parseHex(ink) ?? [], shown) >= 4.5, `${ink} over frame ${frame}`);
      }
    }
  }
});

// The light theme's Inspector over a white page: the dense overlay fill, lifted by its top falloff. The brightest
// backdrop a media control or a word drawn on the overlay sits on.
const over = (fill: string, backdrop: readonly number[]) => {
  const alpha = Number.parseInt(fill.slice(7, 9) || 'FF', 16) / 255;
  return (parseHex(fill) ?? []).map((channel, index) => channel * alpha + backdrop[index] * (1 - alpha));
};
const brightOverlay = (resolved: typeof theme) => {
  const { overlay } = resolved.surfaceRoles;
  const falloff = overlay.falloff.match(/#[0-9A-F]{8}/i)?.[0] ?? '';
  return over(falloff, over(overlay.fills.dense, [255, 255, 255]));
};

test('a hovered media control on the light Inspector keeps its label at 4.5:1 and still lifts above its rest', () => {
  const backdrop = brightOverlay(theme);
  const hover = surfaceState(theme, 'control', 'hover', true).backgroundColor ?? '';
  const rest = theme.surfaceRoles.control.media.background;
  assert.ok(contrast(parseHex(theme.media.text) ?? [], over(hover, backdrop)) >= 4.5,
    `${theme.media.text} under the ${hover} hover on the light overlay`);
  assert.ok(over(hover, backdrop)[0] > over(rest, backdrop)[0], 'the hover reads lighter than the rest fill');
});

test('a known word drawn on media reads at 4.5:1 on every media backdrop in every theme', () => {
  for (const document of builtInThemes) {
    const resolved = resolveTheme(document);
    const ink = parseHex(resolved.media.success);
    assert.ok(ink, `${document.id} defines a media success ink`);
    const backdrops = [[0, 0, 0], over(resolved.media.panel, [255, 255, 255]), brightOverlay(resolved)];
    for (const backdrop of backdrops) {
      assert.ok(contrast(ink, backdrop) >= 4.5, `${document.id} known-word ink over ${backdrop.map(Math.round)}`);
    }
  }
});

test('a state that is only a word reads at 4.5:1 wherever it can stand, in every theme', () => {
  for (const document of builtInThemes) {
    const resolved = resolveTheme(document);
    const grounds = { content: [parseHex(resolved.surfaceRoles.page.background), parseHex(resolved.colors.surface)],
      media: [[0, 0, 0], over(resolved.media.panel, [255, 255, 255]), brightOverlay(resolved)] };
    for (const palette of ['content', 'media'] as const) for (const tone of ['neutral', 'info', 'positive', 'negative', 'warning'] as const) {
      const ink = (stateInk(resolved, tone, palette).match(/\d+/g) ?? []).map(Number);
      for (const ground of grounds[palette]) assert.ok(contrast(ink, ground ?? []) >= 4.5, `${document.id} ${palette} ${tone} on ${ground?.map(Math.round)}: ${contrast(ink, ground ?? [])}`);
    }
  }
});

test('every part of an explanation reads at 4.5:1 on its own card, with a black or a white page behind the glass', () => {
  for (const document of builtInThemes) {
    const resolved = resolveTheme(document);
    for (const part of ['translation', 'meaning', 'grammar'] as const) {
      const card = resolved.surfaceRoles[part];
      for (const page of [over(resolved.surfaceRoles.overlay.fills.dense, [0, 0, 0]), brightOverlay(resolved)]) {
        const shown = over(card.background, page);
        const inner = over(resolved.surfaceRoles.inset.media.background, shown);
        for (const [ink, ground] of [[card.border, shown], [resolved.media.text, shown], [resolved.media.muted, inner]] as const)
          assert.ok(contrast(parseHex(ink) ?? [], ground) >= 4.5, `${document.id} ${part}: ${ink} on ${ground.map(Math.round)}`);
      }
    }
  }
});

test('a disabled accent control takes the neutral control look; other roles keep theirs', () => {
  const disabled: InteractionState = { hovered: false, pressed: false, focused: false, disabled: true };
  const control = theme.surfaceRoles.control;
  assert.deepEqual(surfaceInteraction(theme, disabled, { role: 'accent' }).style, { backgroundColor: control.background,
    borderColor: control.border, _web: { boxShadow: `inset 0 0 0 1px ${control.border}` } });
  assert.deepEqual(surfaceInteraction(theme, disabled, { role: 'control' }).style, {});
});

test('a pressed control looks different from a hovered one on every control look', () => {
  const hovered: InteractionState = { hovered: true, pressed: false, focused: false, disabled: false };
  const pressedOver: InteractionState = { ...hovered, pressed: true };
  const looks = [{ role: 'control' as const }, { role: 'control' as const, media: true }, { role: 'accent' as const },
    { pill: { tone: 'info' as const, palette: 'media' as const } }, { pill: { tone: 'positive' as const } }];
  for (const look of looks) {
    const hover = surfaceInteraction(theme, hovered, look).style;
    const press = surfaceInteraction(theme, pressedOver, look).style;
    assert.notDeepEqual(press, hover, JSON.stringify(look));
    assert.notEqual(press._web?.filter, hover._web?.filter, JSON.stringify(look));
    assert.equal(press._web?.boxShadow, theme.pressed.shadow, JSON.stringify(look));
  }
});

test('a control that is open rests set in and still answers the pointer and a press', () => {
  const at = (hovered: boolean, pressed: boolean): InteractionState => ({ hovered, pressed, focused: false, disabled: false });
  for (const document of builtInThemes) {
    const resolved = resolveTheme(document);
    for (const look of [{ role: 'control' as const, open: true }, { role: 'control' as const, media: true, open: true },
      { role: 'popover' as const, media: true, open: true }, { pill: { tone: 'neutral' as const, palette: 'media' as const }, open: true }]) {
      const looks = [surfaceInteraction(resolved, at(false, false), { ...look, open: false }), surfaceInteraction(resolved, at(false, false), look),
        surfaceInteraction(resolved, at(true, false), look), surfaceInteraction(resolved, at(true, true), look)].map(look => JSON.stringify(look.style));
      assert.equal(new Set(looks).size, 4, `${document.name} ${JSON.stringify(look)}`);
    }
    assert.deepEqual(surfaceInteraction(resolved, { ...at(false, false), disabled: true }, { role: 'control', open: true }).style, {});
  }
});

test('the control style parts own disjoint style keys in every state, so their order cannot change a result', () => {
  for (const state of everyState) {
    const surface = surfaceInteraction(theme, state, { pill: { tone: 'negative' } }).style;
    const motion = pressMotion(state).style;
    const feedback = interactionFeedback(theme, state).style;
    const owned = [surface, motion, feedback].flatMap(keys);
    assert.equal(new Set(owned).size, owned.length, `${label(state)}: ${owned.join(', ')}`);
    assert.deepEqual(compose(surface, motion, feedback), compose(feedback, motion, surface), label(state));
  }
});

test('compose layers later fragments over earlier ones and merges their web styles', () => {
  assert.deepEqual(compose({ opacity: 1, _web: { cursor: 'pointer', filter: 'none' } }, null, undefined,
    { opacity: 0.5, _web: { filter: 'brightness(1.08)' } }),
  { opacity: 0.5, _web: { cursor: 'pointer', filter: 'brightness(1.08)' } });
  assert.deepEqual(compose({ opacity: 1 }, null), { opacity: 1 });
  assert.deepEqual(compose(), {});
});

test('chained handlers run the style part first, then the caller with the event', () => {
  const calls: string[] = [];
  const handlers = chainHandlers(
    { onHoverIn: () => calls.push('own hover'), onBlur: () => calls.push('own blur') },
    { onHoverIn: (event: string) => calls.push(`caller hover ${event}`), onBlur: null },
  );
  handlers.onHoverIn('pointer');
  handlers.onBlur('focus' as never);
  assert.deepEqual(calls, ['own hover', 'caller hover pointer', 'own blur']);
});

test('the hover hint names icon-only and unavailable controls and gives the reason only while disabled', () => {
  for (const state of everyState) {
    const reason = state.disabled ? 'Open a source first' : undefined;
    assert.deepEqual(tooltipContent(state, { name: 'Play', iconOnly: true }), { title: 'Play', detail: undefined }, label(state));
    assert.deepEqual(tooltipContent(state, { name: 'Play', iconOnly: false, hint: 'Open a source first' }),
      { title: reason ? 'Play' : undefined, detail: reason }, label(state));
    assert.deepEqual(tooltipContent(state, { name: 'Play', iconOnly: false, tooltip: 'Play from here', hint: 'Open a source first' }),
      { title: 'Play from here', detail: reason }, label(state));
    assert.deepEqual(tooltipContent(state, { name: 'Play', iconOnly: false }), { title: undefined, detail: undefined }, label(state));
  }
});
