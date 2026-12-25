import { useLayoutEffect, useRef, useState } from 'react';
import {
  LEVEL_STARS, LEVEL_STAR_PATH,
  levelStarsRank, levelStarsAvailableWidth, levelStarsCollapsed,
} from './LevelStars.types';
import { levelInk } from './wordColor';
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

/** A rectangle in the line's own axes: in vertical flow the inline axis runs down the page. */
function rectangle(element: Element | null, vertical: boolean): LevelStarsRect | null {
  if (!element) return null;
  const { left, top, width, height } = element.getBoundingClientRect();
  return vertical ? { x: top, y: left, width: height, height: width } : { x: left, y: top, width, height };
}

/** The element beside the word in its line. A reading or a source segment wraps some words, so the neighbour may be
 * inside or outside such a wrapper; the search ends at the block that holds the line. */
function neighbour(word: Element, side: 'previous' | 'next'): Element | null {
  const sibling = side === 'next' ? 'nextElementSibling' : 'previousElementSibling';
  const child = side === 'next' ? 'firstElementChild' : 'lastElementChild';
  let node = word;
  while (!node[sibling]) {
    const parent = node.parentElement;
    if (!parent || !/^(inline|ruby)/.test(getComputedStyle(parent).display) || getComputedStyle(parent).display.includes('flex')) return null;
    node = parent;
  }
  let found = node[sibling];
  // A word ends the search: what it holds is its own letters and stars.
  while (found?.[child] && found.tagName !== 'BUTTON' && !found[child].hasAttribute('data-level-stars')) found = found[child];
  return found;
}

/**
 * Stars only: place directly inside the positioned, non-fragmented word element.
 * Its element siblings must be neighboring words; keep overflow visible and
 * reserve annotation space in the owning line. No word wrapper or hit target.
 */
export function LevelStars({ rank, label, page, size = 'medium', collapse = 'auto', margin = LEVEL_STARS.margin }: LevelStarsProps) {
  const root = useRef<HTMLSpanElement>(null);
  const [availableWidth, setAvailableWidth] = useState(Infinity);
  // Vertical text puts the stars beside the word's column, not under it where the next glyph sits.
  const [flow, setFlow] = useState('horizontal-tb');
  const vertical = flow.startsWith('vertical');
  const visualRank = levelStarsRank(rank);
  const metrics = LEVEL_STARS.sizes[size];
  const collapsed = levelStarsCollapsed(collapse, visualRank * metrics.star, availableWidth);
  const ink = levelInk(visualRank, page);

  // The page can change its direction while the word stays, so every render asks again.
  useLayoutEffect(() => {
    const word = root.current?.parentElement;
    if (word) setFlow(getComputedStyle(word).writingMode);
  });
  useLayoutEffect(() => {
    const word = root.current?.parentElement;
    if (!word || collapse !== 'auto') return;
    const previous = neighbour(word, 'previous'), next = neighbour(word, 'next');
    // The box that lays the word out: what only holds it in its line has no size to follow.
    let row = word.parentElement;
    while (row?.parentElement && getComputedStyle(row).display === 'inline') row = row.parentElement;
    const measure = () => {
      const bounds = rectangle(word, vertical);
      if (!bounds) return;
      let available = levelStarsAvailableWidth({
        word: bounds,
        previous: rectangle(previous, vertical),
        next: rectangle(next, vertical),
      }, margin);
      if (row) {
        const style = getComputedStyle(row);
        // A flex heading's missing neighbor does not grant space outside its
        // row. Inline prose keeps the reference's unbounded edge behavior.
        if ((style.display === 'flex' || style.display === 'inline-flex')
          && (style.flexDirection === 'row' || style.flexDirection === 'row-reverse')) {
          const boundary = rectangle(row, vertical);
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
    const dispose = [word, previous, next, row]
      .filter((element): element is Element => element !== null)
      .map(element => observeResize(element, measure));
    return () => { for (const release of dispose) release(); };
  }, [visualRank, size, collapse, margin, vertical]);

  if (visualRank === 0) return null;
  return <span ref={root} role="img" aria-label={label} data-level-stars="" data-rank={visualRank}
    data-collapsed={collapsed} style={{
      // Logical insets follow the writing mode: under the word in horizontal text, beside its letters in vertical text.
      position: 'absolute', insetBlockEnd: vertical ? LEVEL_STARS.columnEnd : LEVEL_STARS.bottom, insetInlineStart: '50%',
      transform: vertical ? 'translateY(-50%)' : 'translateX(-50%)',
      display: 'flex', width: 'max-content', justifyContent: 'center', alignItems: 'center',
      padding: LEVEL_STARS.padding, gap: 0, pointerEvents: 'none', userSelect: 'none',
      fontSize: '0.8em', textAlign: 'center',
    }}>
    {collapsed ? <span aria-hidden data-level-stars-count="" style={{
      position: 'relative', insetBlockStart: -metrics.star / 2, display: 'inline-block', textOrientation: 'upright', color: ink.color,
      fontSize: metrics.count, lineHeight: `${metrics.star}px`, fontWeight: LEVEL_STARS.countWeight,
    }}>{visualRank}</span> : null}
    {Array.from({ length: collapsed ? 1 : visualRank }, (_, index) => <span key={index} aria-hidden
      data-level-star="" style={{
        display: 'inline-block', position: 'relative', width: metrics.star, height: metrics.star, flexShrink: 0,
      }}>
      <svg width={metrics.star} height={metrics.star} viewBox="0 0 24 24" fill={ink.color}
        aria-hidden focusable="false" style={{
          position: 'absolute', insetBlockStart: 0, insetInlineStart: '50%',
          transform: flow === 'vertical-rl' ? 'translate(50%, -50%)' : 'translate(-50%, -50%)',
          overflow: 'visible',
          filter: ink.glow ? `drop-shadow(0px 0px ${LEVEL_STARS.glow}px currentColor)` : undefined,
        }}><path d={LEVEL_STAR_PATH} /></svg>
    </span>)}
  </span>;
}
