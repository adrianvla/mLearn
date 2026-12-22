import type { ComponentType } from 'react';
import { useUnistyles } from 'react-native-unistyles';
import type { GalleryFixture } from '../src/fixtures';

/** Readings sit on subtitles and in the Inspector, both media surfaces, in their word's ink. */
function MediaInk({ Component, props }: { readonly Component: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown> }) {
  const { theme } = useUnistyles();
  return <Component {...props} color={theme.media.text} />;
}

export default {
  stage: 'media',
  props: { contour: { id: 'contour', reading: 'reading', label: 'Falling', color: null, attribution: '',
    followingHeight: null, units: [{ text: 'rea', height: 1 }, { text: 'ding', height: 0 }] } },
  render: (Component, props) => <MediaInk Component={Component} props={props} />,
} satisfies GalleryFixture;
