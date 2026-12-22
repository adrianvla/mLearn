import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

export default {
  props: { segments: [{ text: 'Inline' }, { text: 'word', reading: { text: 'reading', attribution: '' } }] },
  // Hidden text is transparent by design: it is the hit area over a page image.
  omit: ['hiddenText'],
  render: (Component, props) => <DocumentInk Component={Component} props={props} />,
} satisfies GalleryFixture;
