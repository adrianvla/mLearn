import type { GalleryFixture } from '../src/fixtures';

const share = [0.5, 0.52, 0.6, 0.63, 0.7, 0.71];
const month = 28 * 86_400_000;
export default {
  props: { label: 'How well words stay', from: 'July 2026', to: 'Now',
    points: share.map((value, at) => ({ at: at * month, value, low: value - 0.3 / (at + 1), high: Math.min(1, value + 0.3 / (at + 1)) })) },
} satisfies GalleryFixture;
