import { Text } from '@mlearn/ui/text';
import type { GalleryFixture } from '../src/fixtures';

/** Drawn over video in the product, so it is staged on the media stage. */
export default {
  stage: 'media',
  props: { children: <Text>Content</Text> },
} satisfies GalleryFixture;
