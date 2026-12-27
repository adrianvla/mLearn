'use dom';

import { useEffect, useRef } from 'react';
import type { DOMProps } from 'expo/dom';
import type { DocumentAppearance } from '@mlearn/contracts';
import { InlineDocumentBlock } from '@mlearn/ui/document';
import type { DocumentWriting } from '@mlearn/ui/writing';

type Display = Parameters<typeof InlineDocumentBlock>[0]['display'];
const appearance = (font: DocumentAppearance['font']): DocumentAppearance =>
  ({ font, fontSize: 16, lineHeight: 1.375, letterSpacing: 0, writingMode: 'horizontal' } as DocumentAppearance);

/** The document's own text in both font choices, and the canvas, one row for each language. */
export default function ShapesDocument({ letters, cell, writings, onDrawn }: {
  readonly letters: readonly string[];
  readonly cell: number;
  readonly writings: readonly DocumentWriting[];
  readonly dom?: DOMProps;
  readonly onDrawn: () => Promise<void>;
}) {
  useEffect(() => { requestAnimationFrame(() => requestAnimationFrame(() => { void onDrawn(); })); }, []);
  const display = (writing: DocumentWriting) => ({ writing, textScale: 1, color: '#111111', knownColor: '#111111', background: '#ffffff',
    muted: '#111111', caption: { fontSize: 8, lineHeight: 10, fontWeight: 400, _web: { fontFamily: 'sans-serif' } } }) as unknown as Display;
  return <div style={{ border: '3px solid #00cc00', width: cell * letters.length, background: '#ffffff' }}>
    {(['serif', 'sans'] as const).flatMap(font => writings.map((writing, row) => <div key={`${font}-${row}`} style={{ height: cell, overflow: 'hidden' }}>
      <InlineDocumentBlock appearance={appearance(font)} flow="horizontal-tb" display={display(writing)} kind="p" page={null}>
        {letters.map(letter => <span key={letter} style={{ display: 'inline-block', width: cell, height: cell, textAlign: 'center' }}>{letter}</span>)}
      </InlineDocumentBlock></div>))}
    {writings.map((writing, row) => <Row key={row} letters={letters} cell={cell} writing={writing} />)}
  </div>;
}

function Row({ letters, cell, writing }: { readonly letters: readonly string[]; readonly cell: number; readonly writing: DocumentWriting }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const scale = 3;
  useEffect(() => {
    const context = canvas.current?.getContext('2d');
    if (!context) return;
    context.setTransform(scale, 0, 0, scale, 0, 0);
    context.clearRect(0, 0, cell * letters.length, cell);
    context.fillStyle = '#111111'; context.textAlign = 'center'; context.textBaseline = 'middle';
    context.font = `16px ${writing.theme}`;
    letters.forEach((letter, at) => { context.fillText(letter, (at + 0.5) * cell, cell / 2); });
  });
  return <canvas ref={canvas} lang={writing.lang} width={cell * letters.length * scale} height={cell * scale}
    style={{ display: 'block', width: cell * letters.length, height: cell }} />;
}
