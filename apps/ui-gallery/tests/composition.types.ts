import type { ComponentProps } from 'react';
import type { ResolvedTheme } from '@mlearn/theme';
import type { Badge } from '../../../packages/ui/src/Badge';
import type { Button } from '../../../packages/ui/src/Button';
import type { FailureNotice } from '../../../packages/ui/src/FailureNotice';
import type { Facts } from '../../../packages/ui/src/Layout';
import type { Menu } from '../../../packages/ui/src/Menu';
import type { Select } from '../../../packages/ui/src/Select';
import type { Text } from '../../../packages/ui/src/primitives/Text';
import { compose, interactionFeedback, pressMotion } from '../../../packages/ui/src/primitives/StylePart';
import { surfaceInteraction } from '../../../packages/ui/src/primitives/Surface';

declare const theme: ResolvedTheme;
const state = { hovered: false, pressed: false, focused: false, disabled: false };
const feedback = interactionFeedback(theme, state).style;
const motion = pressMotion(state).style;
const control = surfaceInteraction(theme, state, { role: 'control' }).style;
const tile = surfaceInteraction(theme, state, { role: 'tile' }).style;
compose(tile, feedback);
compose(control, motion, feedback);
// @ts-expect-error Interactive feedback needs a surface, even when idle.
compose(feedback);
// @ts-expect-error Motion and a plain background are not a role.
compose({ backgroundColor: theme.colors.surface }, motion, feedback);
// @ts-expect-error An optional role cannot guarantee a surface.
compose(state.pressed ? tile : undefined, feedback);

// A control takes its look from the surface it stands on. What it does, it says itself.
type Refuses<Props, Prop extends string, Value> = Prop extends keyof Props ? Value extends Props[Prop] ? 'allows it' : true : true;
const refused = <Props, Prop extends string, Value>(answer: Refuses<Props, Prop, Value>) => answer;
refused<ComponentProps<typeof Button>, 'variant', 'secondary'>('allows it');
refused<ComponentProps<typeof Button>, 'surface', 'media'>(true);
refused<ComponentProps<typeof Button>, 'variant', 'media'>(true);
refused<ComponentProps<typeof Button>, 'variant', 'mediaSelect'>(true);
refused<ComponentProps<typeof Button>, 'variant', 'glass'>(true);
refused<ComponentProps<typeof Text>, 'tone', 'media'>(true);
refused<ComponentProps<typeof Badge>, 'tone', 'media'>(true);
refused<ComponentProps<typeof FailureNotice>, 'tone', 'media'>(true);
refused<ComponentProps<typeof Facts>, 'tone', 'media'>(true);
refused<ComponentProps<typeof Select>, 'variant', 'media'>(true);
refused<ComponentProps<typeof Menu>, 'variant', 'media'>(true);
// @ts-expect-error The twin: a prop that exists is not refused.
refused<ComponentProps<typeof Button>, 'variant', 'secondary'>(true);
