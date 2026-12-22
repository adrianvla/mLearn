import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

export default {
  props: { segments: [{ text: 'Inline' }, { text: 'word', reading: { text: 'reading', attribution: '' } }] },
  // Hidden text is transparent by design: it is the hit area over a page image.
  omit: ['hiddenText'],
  // A known word takes the success ink of the surface it is drawn on: media for subtitles and the Inspector title.
  variants: [
    { name: 'Known word on a subtitle', props: { variant: 'subtitle', status: 'claimed_known' } },
    { name: 'Known word as the Inspector title', props: { variant: 'inspectionTitle', status: 'assessed_known' } },
    { name: 'Known word in a page', props: { variant: 'body', status: 'claimed_known' } },
  ],
  render: (Component, props) => <DocumentInk Component={Component} props={props} />,
} satisfies GalleryFixture;
