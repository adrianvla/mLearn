import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { facts: [{ label: 'Word', value: 'bridge' }, { label: 'Meaning', value: 'a structure that spans a river' }] },
} satisfies GalleryFixture;
