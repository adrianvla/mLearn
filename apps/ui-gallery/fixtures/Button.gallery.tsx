import type { GalleryFixture } from '../src/fixtures';
import type { ButtonProps } from '@mlearn/ui/button';

// The sampled variant product need not include the Inspector's exact control.
export default {
  variants: [{ name: 'Inspector action', props: {
    label: 'Copy selected text', iconOnly: true, icon: 'copy', variant: 'media', size: 'compact',
  } satisfies ButtonProps }, { name: 'Inspector footer action', props: {
    label: 'Known', variant: 'secondary', tone: 'positive', surface: 'media',
  } satisfies ButtonProps }, { name: 'Inspector sense', props: {
    label: 'a young person of either sex', variant: 'option', surface: 'media',
  } satisfies ButtonProps }, { name: 'Action with shortcut', props: {
    label: 'Reveal', shortcut: 'Space', variant: 'primary',
  } satisfies ButtonProps }, { name: 'Unavailable, with its reason', props: {
    label: 'Previous page', variant: 'secondary', disabled: true, accessibilityHint: 'This is the first page.',
  } satisfies ButtonProps }, { name: 'Beside a time', props: {
    label: 'Show analysis', variant: 'link', size: 'compact',
  } satisfies ButtonProps }],
} satisfies GalleryFixture;
