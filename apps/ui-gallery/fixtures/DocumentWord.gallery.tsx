import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

export default {
  // Hidden text is transparent by design: it is the hit area over a page image.
  omit: ['hiddenText'],
  render: (Component, props) => <DocumentInk Component={Component} props={props} display={values => ({ display: values })} />,
} satisfies GalleryFixture;
