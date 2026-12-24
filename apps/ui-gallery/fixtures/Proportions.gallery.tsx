import type { GalleryFixture } from '../src/fixtures';

export default {
  props: { parts: [{ label: 'Correct', count: 41, tone: 'positive' }, { label: 'Almost', count: 6, tone: 'warning' },
    { label: 'Incorrect', count: 13, tone: 'negative' }] },
} satisfies GalleryFixture;
