import { Text } from '@mlearn/ui/text';
import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

export default {
  props: {
    appearance: { writingMode: 'auto', font: 'source', fontSize: 16, lineHeight: 1.6, letterSpacing: 0 },
    kind: 'paragraph', page: null, children: <Text>Paragraph</Text>,
  },
  render: (Component, props) => <DocumentInk Component={Component} props={props} display={values => ({ display: values })} />,
  height: 160,
} satisfies GalleryFixture;
