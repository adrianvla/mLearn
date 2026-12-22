import { useLayoutEffect, useRef, useState } from 'react';
import {
  LEVEL_STARS, LEVEL_STAR_PALETTE, LEVEL_STAR_PATH,
  levelStarsRank, levelStarsAvailableWidth, levelStarsCollapsed,
} from './LevelStars.types';
import type { LevelStarsProps, LevelStarsRect } from './LevelStars.types';

const resizeCallbacks = new Map<Element, Set<() => void>>();
let resizeObserver: ResizeObserver | undefined;

function observeResize(element: Element, callback: () => void): () => void {
  if (typeof ResizeObserver === 'undefined') return () => {};
  resizeObserver ??= new ResizeObserver(entries => {
    const pending = new Set<() => void>();
    for (const entry of entries) {
      for (const notify of resizeCallbacks.get(entry.target) ?? []) pending.add(notify);
    }
    for (const notify of pending) notify();
  });
  let callbacks = resizeCallbacks.get(element);
  if (!callbacks) {
    callbacks = new Set();
    resizeCallbacks.set(element, callbacks);
    resizeObserver.observe(element);
  }
  callbacks.add(callback);
  return () => {
    const current = resizeCallbacks.get(element);
    current?.delete(callback);
    if (current?.size === 0) {
      resizeCallbacks.delete(element);
      resizeObserver?.unobserve(element);
    }
    if (resizeCallbacks.size === 0) {
      resizeObserver?.disconnect();
      resizeObserver = undefined;
    }
  };
}

/** A one-pixel rim in the word's ink around the count digit. */
const inkEdge = [[1, 0], [-1, 0], [0, 1], [0, -1]].map(([x, y]) => `${x}px ${y}px 0 currentColor`).join(', ');

/** A rectangle in the line's own axes: in vertical flow the inline axis runs down the page. */
function rectangle(element: Element | null, vertical: boolean): LevelStarsRect | null {
  if (!element) return null;
  const { left, top, width, height } = element.getBoundingClientRect();
  return vertical ? { x: top, y: left, width: height, height: width } : { x: left, y: top, width, height };
}

/**
 * Stars only: place directly inside the positioned, non-fragmented word element.
 * Its element siblings must be neighboring words; keep overflow visible and
 * reserve annotation space in the owning line. No word wrapper or hit target.
 */
export function LevelStars({ rank, label, size = 'medium', collapse = 'auto', margin = LEVEL_STARS.margin }: LevelStarsProps) {
  const root = useRef<HTMLSpanElement>(null);
  const [availableWidth, setAvailableWidth] = useState(Infinity);
  // Vertical text puts the stars beside the word's column, not under it where the next glyph sits.
  const [vertical, setVertical] = useState(false);
  const visualRank = levelStarsRank(rank);
  const metrics = LEVEL_STARS.sizes[size];
  const collapsed = levelStarsCollapsed(collapse, visualRank * metrics.star, availableWidth);
  const palette = LEVEL_STAR_PALETTE[visualRank - 1] ?? LEVEL_STAR_PALETTE[0];

  useLayoutEffect(() => {
    const word = root.current?.parentElement;
    if (!word) return;
    const flowsVertically = getComputedStyle(word).writingMode.startsWith('vertical');
    setVertical(flowsVertically);
    if (collapse !== 'auto') return;
    const row = word.parentElement;
    const measure = () => {
      const bounds = rectangle(word, flowsVertically);
      if (!bounds) return;
      let available = levelStarsAvailableWidth({
        word: bounds,
        previous: rectangle(word.previousElementSibling, flowsVertically),
        next: rectangle(word.nextElementSibling, flowsVertically),
      }, margin);
      if (row) {
        const style = getComputedStyle(row);
        // A flex heading's missing neighbor does not grant space outside its
        // row. Inline prose keeps the reference's unbounded edge behavior.
        if ((style.display === 'flex' || style.display === 'inline-flex')
          && (style.flexDirection === 'row' || style.flexDirection === 'row-reverse')) {
          const boundary = rectangle(row, flowsVertically);
          if (boundary) {
            const center = bounds.x + bounds.width / 2;
            const inside = Math.max(0, 2 * Math.min(center - boundary.x, boundary.x + boundary.width - center));
            available = Math.min(available, inside);
          }
        }
      }
      setAvailableWidth(available);
    };
    measure();
    const dispose = [word, word.previousElementSibling, word.nextElementSibling, row]
      .filter((element): element is Element => element !== null)
      .map(element => observeResize(element, measure));
    return () => { for (const release of dispose) release(); };
  }, [visualRank, size, collapse, margin]);

  if (visualRank === 0) return null;
  return <span ref={root} role="img" aria-label={label} data-level-stars="" data-rank={visualRank}
    data-collapsed={collapsed} style={{
      // Logical insets follow the writing mode: under the word in horizontal text, beside its column in vertical text.
      position: 'absolute', insetBlockEnd: LEVEL_STARS.bottom, insetInlineStart: '50%',
      transform: vertical ? 'translateY(-50%)' : 'translateX(-50%)',
      display: 'flex', width: 'max-content', justifyContent: 'center', alignItems: 'center',
      padding: LEVEL_STARS.padding, gap: 0, pointerEvents: 'none', userSelect: 'none',
      fontSize: '0.8em', textAlign: 'center',
    }}>
    {collapsed ? <span aria-hidden data-level-stars-count="" style={{
      position: 'relative', top: -metrics.star / 2, display: 'inline-block',
      // The glyph keeps the v2 palette; `color` stays the word's ink, which rims it, so the digit reads on light
      // and dark pages alike. The palette filter leaves near-black and near-white ink as it is.
      WebkitTextFillColor: LEVEL_STARS.baseColor, textShadow: inkEdge, fontSize: metrics.count, lineHeight: `${metrics.star}px`,
      fontWeight: LEVEL_STARS.countWeight, opacity: LEVEL_STARS.opacity, filter: palette.filter,
    }}>{visualRank}</span> : null}
    {Array.from({ length: collapsed ? 1 : visualRank }, (_, index) => <span key={index} aria-hidden
      data-level-star="" style={{
        display: 'inline-block', position: 'relative', width: metrics.star, height: metrics.star, flexShrink: 0,
      }}>
      <svg width={metrics.star} height={metrics.star} viewBox="0 0 24 24" fill={LEVEL_STARS.baseColor}
        stroke="currentColor" strokeWidth={LEVEL_STARS.edge} strokeLinejoin="round" paintOrder="stroke"
        aria-hidden focusable="false" style={{
          position: 'absolute', top: 0, left: '50%', transform: 'translate(-50%, -50%)',
          overflow: 'visible', opacity: LEVEL_STARS.opacity,
          filter: `${palette.filter} drop-shadow(0px 0px ${LEVEL_STARS.glow}px currentColor)`,
        }}><path d={LEVEL_STAR_PATH} /></svg>
    </span>)}
  </span>;
}
