import { useLayoutEffect, useState, type RefObject } from 'react';
import { Platform, useWindowDimensions, type Text as NativeText, type TextLayoutEvent } from 'react-native';
import { splitsWord } from './writingParts';

interface Fit { readonly step: number; readonly breaks: boolean }
const whole: Fit = { step: 0, breaks: false };

/** The first of the sizes at which no word is wider than the room around the text. If even the last is too large, the
 * text has to break inside a word. */
export function useFitting(target: RefObject<NativeText | null>, sizes: readonly number[], text: string) {
  const { width: window } = useWindowDimensions();
  // A phone that is turned starts again. A browser watches the room itself.
  const key = `${sizes.join(' ')} ${Platform.OS === 'web' ? '' : window} ${text}`;
  const [found, setFound] = useState({ key, fit: whole });
  const fit = found.key === key ? found.fit : whole;
  const settle = (next: Fit) => setFound(now => now.key === key && now.fit.step === next.step && now.fit.breaks === next.breaks ? now : { key, fit: next });
  // A browser says how wide the longest word is, before anything is shown.
  useLayoutEffect(() => {
    const node: unknown = target.current;
    if (Platform.OS !== 'web' || !(node instanceof HTMLElement) || !node.parentElement) return;
    const room = node.parentElement;
    const measure = () => {
      const { fontSize, width, maxWidth, hyphens } = node.style;
      Object.assign(node.style, { fontSize: `${sizes[0]}px`, width: 'min-content', maxWidth: 'none', hyphens: 'manual' });
      const needed = node.getBoundingClientRect().width / sizes[0]!;
      Object.assign(node.style, { fontSize, width, maxWidth, hyphens });
      const { paddingLeft, paddingRight } = getComputedStyle(room);
      const free = room.clientWidth - parseFloat(paddingLeft) - parseFloat(paddingRight);
      const step = sizes.findIndex(size => needed * size <= free);
      settle(step < 0 ? { step: sizes.length - 1, breaks: true } : { step, breaks: false });
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(room);
    return () => { observer.disconnect(); };
  }, [key]);
  // A phone tells the lines it made.
  const onTextLayout = Platform.OS === 'web' ? undefined : ({ nativeEvent: { lines } }: TextLayoutEvent) => {
    if (fit.breaks || !lines.some((line, at) => splitsWord(line.text, lines[at + 1]?.text ?? ''))) return;
    settle(fit.step < sizes.length - 1 ? { step: fit.step + 1, breaks: false } : { step: fit.step, breaks: true });
  };
  return { ...fit, onTextLayout };
}
