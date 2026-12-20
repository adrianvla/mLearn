import type { ResolvedTheme } from '@mlearn/theme';
import { compose, interactionFeedback, pressMotion } from '../../../packages/ui/src/primitives/Capability';
import { surfaceInteraction } from '../../../packages/ui/src/primitives/Surface';

declare const theme: ResolvedTheme;
const state = { hovered: false, pressed: false, focused: false, disabled: false };
const feedback = interactionFeedback(theme, state).style;
const motion = pressMotion(state).style;
const control = surfaceInteraction(theme, state, { role: 'control' }).style;
const card = surfaceInteraction(theme, state, { role: 'card' }).style;
compose(card, feedback);
compose(control, motion, feedback);
// @ts-expect-error Interactive feedback needs a surface, even when idle.
compose(feedback);
// @ts-expect-error Motion and a plain background are not a role.
compose({ backgroundColor: theme.colors.surface }, motion, feedback);
// @ts-expect-error An optional role cannot guarantee a surface.
compose(state.pressed ? card : undefined, feedback);
