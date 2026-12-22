import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { value: 'deck', options: [{ value: 'file', label: 'Material file' }, { value: 'deck', label: 'Anki deck' },
    { value: 'collection', label: 'Anki collection' }] },
} satisfies GalleryFixture;
