import { Text } from '@mlearn/ui/text';
import { documentDisplay } from './documentDisplay';
import type { GalleryFixture } from '../src/fixtures';

export default {
  props: {
    appearance: { writingMode: 'auto', font: 'source', fontSize: 16, lineHeight: 1.6, letterSpacing: 0 },
    display: documentDisplay, kind: 'paragraph', page: null, children: <Text>Paragraph</Text>,
  },
  height: 160,
} satisfies GalleryFixture;
