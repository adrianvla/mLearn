import { useState, type ComponentType } from 'react';
import { Button } from '@mlearn/ui/button';
import type { GalleryFixture } from '../src/fixtures';

function ControlledDialog({ Dialog, props }: { readonly Dialog: ComponentType<Record<string, unknown>>; readonly props: Record<string, unknown> }) {
  const [open, setOpen] = useState(false);
  return <Dialog {...props} open={open} onOpenChange={setOpen} trigger={<Button label="Open dialog" variant="secondary" />} />;
}

export default {
  omit: ['open'],
  render: (Dialog, props) => <ControlledDialog Dialog={Dialog} props={props} />,
} satisfies GalleryFixture;
