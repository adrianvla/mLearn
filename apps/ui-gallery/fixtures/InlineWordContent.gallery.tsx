import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { segments: [{ text: 'Inline' }, { text: 'word', reading: { text: 'reading', attribution: '' } }] },
} satisfies GalleryFixture;
