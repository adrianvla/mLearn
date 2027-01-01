import { createContext, useContext, useEffect, useId, useMemo, useRef, useState, type PropsWithChildren, type RefObject } from 'react';
import { View, useWindowDimensions, type PointerEvent, type Text as NativeText } from 'react-native';
import { Portal, PortalHost } from '@rn-primitives/portal';
import { StyleSheet } from 'react-native-unistyles';
import type { Said } from '@mlearn/texts';
import { useTexts } from '@mlearn/texts/react';
import { surface } from './Surface';
import { OnSurface } from './Ground';
import { Text } from './Text';
import { useWritingTag, type InWriting } from './Writing';

type Bounds = { readonly x: number; readonly y: number; readonly width: number; readonly height: number };
/** Where a hint may go: beside its control, inside `area` (the window when null), around what is kept clear. */
type Surroundings = { readonly control: Bounds; readonly area: Bounds | null; readonly kept: readonly (Bounds & Pick<Kept, 'free'>)[] };
// Long enough that passing over a toolbar does not flash hints; the delay is the behavior.
const hoverDelay = 500;
// A touch has no pointer to leave the control: its reason stays long enough to read, then goes.
const touchDuration = 4000;
// The line a learner asked for by a tap is longer, and maybe not in their first language.
const readDuration = 8000;
// One hint shows at a time: opening another closes it, since a touch elsewhere never leaves the first control.
let closeShown = () => {};

/** What a hint leaves free, the most important first: `always` the way out of a failure and the line being looked up,
 * then a panel's `header` with its headword and Close, last a `sentence` the hint only repeats. */
const weight = { always: 1000, header: 30, sentence: 1 } as const;
export type Kept = { readonly target: RefObject<View | NativeText | null>; readonly free: keyof typeof weight };
type Layer = { readonly host?: string; readonly within?: RefObject<View | null>; readonly footer: number; readonly kept: Set<Kept> };
const HintLayerContext = createContext<Layer>({ footer: 0, kept: new Set() });

/** A dialog or the Inspector mounts above the app root, where hints are drawn otherwise: it wraps its content in
 * this layer, inside its full-window overlay, so hints of the controls in it show over it. A panel beside a source
 * passes itself as `within`: its hints stay in it, above its footer, so they never reach the source. */
export function HintLayer({ within, footer = 0, kept, children }: PropsWithChildren<{
  readonly within?: RefObject<View | null>; readonly footer?: number; readonly kept?: readonly Kept[] }>) {
  const host = useId();
  const layer = useMemo<Layer>(() => ({ host, within, footer, kept: new Set(kept) }), [host, within, footer, kept]);
  return <HintLayerContext.Provider value={layer}>{children}<PortalHost name={host} /></HintLayerContext.Provider>;
}

/** Keeps an element clear of the hints of its layer. */
export function useKeptFromHints(target: Kept['target'], free: Kept['free']) {
  const { kept } = useContext(HintLayerContext);
  useEffect(() => {
    const entry = { target, free };
    kept.add(entry);
    return () => { kept.delete(entry); };
  }, [kept, target, free]);
}

const measured = (target: Kept['target']) => new Promise<Bounds | null>(resolve => {
  if (target.current) target.current.measureInWindow((x, y, width, height) => resolve({ x, y, width, height }));
  else resolve(null);
});

/** The one hint owner: names a control under a mouse pointer and, when the control is
 * unavailable, says why, to a touch as well. Screen readers get the same text through the
 * control's accessibility label and hint; a `spoken` hint, which comes only when it is asked for, is read out itself.
 */
export function useTooltip(target: RefObject<View | null>, title: Said | undefined, detail?: Said, quotes: InWriting = true, spoken = false) {
  const id = useId();
  const read = useTexts();
  const layer = useContext(HintLayerContext);
  // The hint is drawn elsewhere, where the language of the screen is not known.
  const writing = useWritingTag(quotes);
  const [surroundings, setSurroundings] = useState<Surroundings | null>(null);
  const request = useRef(0);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const inside = useRef(false);
  const hide = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = null;
    request.current += 1;
    setSurroundings(null);
  };
  useEffect(() => () => { if (timer.current) clearTimeout(timer.current); }, []);
  const show = () => {
    closeShown();
    closeShown = hide;
    const ticket = ++request.current;
    const entries = [...layer.kept];
    void Promise.all([measured(target), layer.within ? measured(layer.within) : null,
      ...entries.map(entry => measured(entry.target))]).then(([control, area, ...boxes]) => {
      if (!control || ticket !== request.current) return;
      setSurroundings({ control, area: area && { ...area, height: area.height - layer.footer },
        kept: boxes.flatMap((box, index) => box && box.width && box.height ? [{ ...box, free: entries[index].free }] : []) });
    });
  };
  const showSoon = () => {
    if (timer.current) clearTimeout(timer.current);
    timer.current = setTimeout(() => {
      timer.current = null;
      show();
    }, hoverDelay);
  };
  // A hint, or the reason a control switched off, may arrive under a resting pointer, which then never enters it.
  const hinted = Boolean(title);
  useEffect(() => { if (!hinted) hide(); else if (inside.current) showSoon(); }, [hinted]);
  const because = read(detail);
  useEffect(() => { if (because && inside.current) showSoon(); }, [because]);
  const resting = {
    onPointerEnter: (event: PointerEvent) => {
      if (event.nativeEvent.pointerType !== 'mouse') return;
      inside.current = true;
      if (title) showSoon();
    },
    onPointerLeave: (event: PointerEvent) => {
      if (event.nativeEvent.pointerType !== 'mouse') return;
      inside.current = false;
      hide();
    },
  };
  /** Shows it at once: until the pointer or the focus leaves, and after a tap long enough to read. */
  const open = () => {
    if (timer.current) clearTimeout(timer.current);
    show();
    timer.current = inside.current ? null : setTimeout(hide, readDuration);
  };
  // Without a hint the press stays with the control: a select opens through its own pointer handler.
  if (!title) return { handlers: resting, tooltip: null, open, hide };
  return {
    open, hide,
    handlers: {
      ...resting,
      onPointerDown: hide,
      onTouchStart: () => {
        if (!detail) return;
        show();
        timer.current = setTimeout(hide, touchDuration);
      },
    },
    tooltip: surroundings ? <Portal name={`tooltip${id}`} hostName={layer.host}><Bubble title={title} detail={detail} quotes={writing} surroundings={surroundings} spoken={spoken} /></Portal> : null,
  };
}

const gap = 6;
const margin = 8;
const grown = (box: Bounds, by: number): Bounds => ({ x: box.x - by, y: box.y - by, width: box.width + 2 * by, height: box.height + 2 * by });
const shared = (a: Bounds, b: Bounds) => Math.max(0, Math.min(a.x + a.width, b.x + b.width) - Math.max(a.x, b.x))
  * Math.max(0, Math.min(a.y + a.height, b.y + b.height) - Math.max(a.y, b.y));

/** The place nearest to the control, below it first, that covers neither the control nor what is kept clear. Where
 * no place is free of everything, the least important gives way first, and a tight fit beats covering. */
function place(size: { readonly width: number; readonly height: number }, { control, area, kept }: Surroundings,
  window: { readonly width: number; readonly height: number }) {
  const { x, y, width, height } = area ?? { x: 0, y: 0, ...window };
  const within = (value: number, from: number, to: number) => Math.max(from, Math.min(value, to));
  const beside = (start: number, end: number, length: number) => [gap, 0].flatMap(space => [end + space, start - length - space]);
  const tops = [control.y + control.height + gap, control.y - gap - size.height,
    ...kept.flatMap(box => beside(box.y, box.y + box.height, size.height))];
  const lefts = [control.x + control.width / 2 - size.width / 2, ...kept.flatMap(box => beside(box.x, box.x + box.width, size.width))];
  const cost = (box: Bounds) => shared(box, control) * weight.always
    + kept.reduce((sum, other) => sum + shared(box, other) * weight[other.free]
      + (other.free === 'sentence' ? 0 : shared(box, grown(other, gap))), 0);
  const distance = (box: Bounds) => Math.hypot(box.x + box.width / 2 - control.x - control.width / 2,
    box.y + box.height / 2 - control.y - control.height / 2);
  return tops.flatMap(top => lefts.map(left => ({ ...size,
    x: within(left, x + margin, x + width - size.width - margin), y: within(top, y + margin, y + height - size.height - margin) })))
    .reduce((best, next) => (cost(next) - cost(best) || distance(next) - distance(best)) < 0 ? next : best);
}

function Bubble({ title, detail, quotes, surroundings, spoken }: { readonly title: Said; readonly detail?: Said; readonly quotes: InWriting; readonly surroundings: Surroundings; readonly spoken: boolean }) {
  const window = useWindowDimensions();
  const [size, setSize] = useState<{ width: number; height: number } | null>(null);
  const { x: left, y: top } = size ? place(size, surroundings, window) : surroundings.control;
  return <View pointerEvents="none" aria-hidden={!spoken} accessibilityLiveRegion={spoken ? 'polite' : undefined} testID="tooltip" style={[styles.bubble, { left, top, opacity: size ? 1 : 0 }]}
    onLayout={event => {
      const { width, height } = event.nativeEvent.layout;
      setSize(current => current?.width === width && current.height === height ? current : { width, height });
    }}>
    <OnSurface role="popover"><Text variant="detail" quotes={quotes}>{title}</Text>
    {detail ? <Text variant="detail" muted quotes={quotes}>{detail}</Text> : null}</OnSurface>
  </View>;
}

const styles = StyleSheet.create(theme => ({
  bubble: {
    position: 'absolute', maxWidth: 280, gap: 2,
    paddingHorizontal: theme.spacing.small, paddingVertical: theme.spacing.tiny + 1,
    // Dense: over a light page the thin popover fill lets the page lift it until the reason line no longer reads.
    ...surface(theme, 'popover', { fill: 'dense', web: { position: 'fixed', zIndex: 1200, userSelect: 'none' } }),
  },
}));
