import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { value: 'one', options: [{ value: 'one', label: 'First option' }, { value: 'two', label: 'Second option' }] },
} satisfies GalleryFixture;
