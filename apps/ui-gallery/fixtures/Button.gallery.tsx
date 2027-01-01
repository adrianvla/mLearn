import type { GalleryFixture } from '../src/fixtures';
import type { ButtonProps } from '@mlearn/ui/button';

export default {
  variants: [{ name: 'Action with shortcut', props: {
    label: 'Reveal', shortcut: 'Space', variant: 'primary',
  } satisfies ButtonProps }, { name: 'Unavailable, with its reason', props: {
    label: 'Previous page', variant: 'secondary', disabled: true, accessibilityHint: 'This is the first page.',
  } satisfies ButtonProps }, { name: 'Beside a time', props: {
    label: 'Show analysis', variant: 'link', size: 'compact',
  } satisfies ButtonProps }],
} satisfies GalleryFixture;
