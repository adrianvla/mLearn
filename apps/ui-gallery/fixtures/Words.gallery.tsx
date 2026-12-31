import { useUnistyles } from 'react-native-unistyles';
import type { GalleryFixture } from '../src/fixtures';

/** Words have no ink of their own: whatever draws them gives it, as here. */
function Inked({ Rendered, props }: { readonly Rendered: Parameters<NonNullable<GalleryFixture['render']>>[0]; readonly props: Record<string, unknown> }) {
  const { theme } = useUnistyles();
  return <Rendered {...props} style={{ ...theme.typography.body, color: theme.colors.text }} />;
}

export default {
  props: { children: 'Children walked home.' },
  render: (Rendered, props) => <Inked Rendered={Rendered} props={props} />,
} satisfies GalleryFixture;
