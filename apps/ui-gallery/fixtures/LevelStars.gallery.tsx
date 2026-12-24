import type { ReactNode } from 'react';
import type { GalleryFixture } from '../src/fixtures';
import { DocumentInk } from './documentInk';

/** Stars sit under the word they belong to, so the gallery gives them one with room below. */
function Word({ children }: { readonly children: ReactNode }) {
  return <span style={{ position: 'relative', display: 'inline-block', fontSize: 24, marginBottom: 16 }}>単語{children}</span>;
}

export default {
  props: { rank: 3 },
  render: (Component, props) => <DocumentInk Component={(inner: Record<string, unknown>) => <Word><Component {...inner} /></Word>} props={props}
    display={values => ({ page: values.background })} />,
} satisfies GalleryFixture;
