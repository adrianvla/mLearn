import { useState, type ComponentType } from 'react';
import { Button } from '@mlearn/ui/button';
import { Text } from '@mlearn/ui/text';
import type { GalleryFixture } from '../src/fixtures';

type Bounds = { x: number; y: number; width: number; height: number };
const bounds: Bounds = { x: 24, y: 24, width: 96, height: 28 };

function ShownPanel({ Panel, props }: { readonly Panel: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown> }) {
  const [shown, setShown] = useState(false);
  return shown ? <Panel {...props} onClose={() => setShown(false)} />
    : <Button label="Show panel" variant="secondary" onPress={() => setShown(true)} />;
}

export default {
  props: {
    title: 'Headword',
    anchor: { ...bounds, measure: (publish: (value: Bounds) => void) => publish(bounds), restoreFocus: () => {} },
    children: <Text>Meaning</Text>,
  },
  render: (Panel, props) => <ShownPanel Panel={Panel} props={props} />,
} satisfies GalleryFixture;
