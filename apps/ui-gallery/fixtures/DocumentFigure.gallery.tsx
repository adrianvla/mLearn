import { caption } from './documentDisplay';
import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { uri: null, alt: 'Figure', error: 'Image unavailable', caption, muted: '#8A8A8A' },
} satisfies GalleryFixture;
