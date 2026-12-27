import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

export default {
  props: { uri: null, alt: 'Figure', error: 'Image unavailable' },
  render: (Component, props) => <DocumentInk Component={Component} props={props}
    display={values => ({ caption: values.caption, writing: values.writing, muted: values.muted })} />,
} satisfies GalleryFixture;
