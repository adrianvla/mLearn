import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { actions: [{ id: 'first', label: 'First action', onPress: () => {} },
    { id: 'second', label: 'Second action', onPress: () => {}, current: true }] },
} satisfies GalleryFixture;
