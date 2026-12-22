import { Text } from '@mlearn/ui/text';
import type { GalleryFixture } from '../src/fixtures';

/** Drawn over video in the product, so it is staged on the media stage with media-toned content. */
export default {
  stage: 'media',
  props: { children: <Text tone="media">Content</Text> },
} satisfies GalleryFixture;
