import type { GalleryFixture } from '../src/fixtures';

export default {
  // A shell fills a window: below this height its header and content compete for the same rows.
  height: 260,
  props: { header: { title: 'Knowledge', icon: 'settings', note: 'One line under the title', back: { label: 'Home', onPress: () => {} } } },
} satisfies GalleryFixture;
