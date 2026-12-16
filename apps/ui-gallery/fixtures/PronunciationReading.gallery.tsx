import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { contour: { id: 'contour', reading: 'reading', label: 'Falling', color: null, attribution: '',
    followingHeight: null, units: [{ text: 'rea', height: 1 }, { text: 'ding', height: 0 }] } },
} satisfies GalleryFixture;
