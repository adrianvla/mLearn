import type { Locator } from '@playwright/test';

/** What the level stars of horizontal text lie on: a letter, a reading, or a star of another word. */
export const coveredByStars = (text: Locator) => text.evaluate(root => {
  type Box = { left: number; right: number; top: number; bottom: number };
  const stars = [...root.querySelectorAll('[data-level-star] svg, [data-level-stars-count]')].map(node => ({
    box: node.getBoundingClientRect() as Box, row: node.closest('[data-level-stars]') }));
  const meets = (a: Box, b: Box) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  const found: string[] = [];
  let measured = 0;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || !node.textContent?.trim() || parent.closest('[data-level-stars], rp')) continue;
    const size = parseFloat(getComputedStyle(parent).fontSize);
    for (let at = 0; at < node.textContent.length; at++) {
      const range = document.createRange();
      range.setStart(node, at); range.setEnd(node, at + 1);
      const rect = range.getBoundingClientRect();
      // A letter is as tall as its font size; the range reports the taller line of the font.
      const middle = (rect.top + rect.bottom) / 2;
      measured += 1;
      if (stars.some(star => meets(star.box, { left: rect.left, right: rect.right, top: middle - size / 2, bottom: middle + size / 2 })))
        found.push(`${parent.closest('rt') ? 'reading' : 'letter'} ${node.textContent[at]}`);
    }
  }
  stars.forEach((star, index) => stars.slice(index + 1).forEach(other => {
    if (star.row !== other.row && meets(star.box, other.box)) found.push('stars of another word');
  }));
  return { stars: stars.length, measured, found };
});
