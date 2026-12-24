import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { items: ['a structure that spans a river', 'the upper part of the nose'] },
  axes: { variant: ['body', 'inspectionBody', 'action'] },
} satisfies GalleryFixture;
