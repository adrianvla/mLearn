import type { ComponentType } from 'react';
import { useUnistyles } from 'react-native-unistyles';
import { wordMaterial } from '@mlearn/ui/surface';
import { useDocumentWriting } from '@mlearn/ui/writing';
import { stagedOnMedia } from '../src/variants';

type DocumentDisplay = ReturnType<typeof useDocumentDisplay>;

/** The display values Reader gives its document (DocumentViewport), from the active theme. */
function useDocumentDisplay() {
  const { theme } = useUnistyles();
  const writing = useDocumentWriting(null, theme.typography.body._web.fontFamily);
  return { background: theme.surfaceRoles.page.background, color: theme.colors.text, knownColor: theme.feedback.success,
    word: wordMaterial(theme, 'content'), selectionColor: theme.source.selection, muted: theme.colors.muted, writing,
    textScale: theme.textScale, caption: theme.typography.detail };
}

/** Document words inherit their ink from the document block around them; the gallery supplies the ink of the stage
 * they are drawn on, and `display` picks the props a component takes from Reader's display values. */
export function DocumentInk({ Component, props, display }: {
  readonly Component: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown>;
  readonly display?: (values: DocumentDisplay) => Record<string, unknown>;
}) {
  const { theme } = useUnistyles();
  const values = useDocumentDisplay();
  return <span style={{ color: stagedOnMedia(props) ? theme.media.text : theme.colors.text }}>
    <Component {...props} {...display?.(values)} />
  </span>;
}
