import type { GalleryFixture } from '../src/fixtures';
import type { ButtonProps } from '@mlearn/ui/button';

// The sampled variant product need not include the Inspector's exact control.
export default {
  variants: [{ name: 'Inspector action', props: {
    label: 'Copy selected text', iconOnly: true, icon: 'copy', variant: 'media', size: 'compact',
  } satisfies ButtonProps }],
} satisfies GalleryFixture;
