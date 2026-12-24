import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { label: 'Developer Mode' },
  axes: { value: [false, true] },
  variants: [{ name: 'Unavailable, with its reason', props: {
    label: 'Developer Mode', value: true, disabled: true, accessibilityHint: 'Wait until settings load.',
  } }],
} satisfies GalleryFixture;
