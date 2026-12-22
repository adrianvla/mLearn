import type { ComponentType } from 'react';
import { useUnistyles } from 'react-native-unistyles';
import type { GalleryFixture } from '../src/fixtures';

/** Icons take their colour from the surface they sit on; the gallery stage is the content theme. */
function Themed({ Component, props }: { readonly Component: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown> }) {
  const { theme } = useUnistyles();
  return <Component {...props} color={theme.colors.text} />;
}

export default {
  render: (Component, props) => <Themed Component={Component} props={props} />,
} satisfies GalleryFixture;
