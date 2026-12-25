import type { Locator } from '@playwright/test';

/** What the level stars of a text lie on, in either writing direction: a letter, a reading, or a star of another word.
 * In a column a reading also keeps one pixel of air. */
export const coveredByStars = (text: Locator) => text.evaluate(root => {
  type Box = { left: number; right: number; top: number; bottom: number };
  const stars = [...root.querySelectorAll('[data-level-star] svg, [data-level-stars-count]')].map(node => ({
    box: node.getBoundingClientRect() as Box, row: node.closest('[data-level-stars]') }));
  const meets = (a: Box, b: Box) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
  // Across its line a letter is as large as its font size; the range reports the taller line of the font.
  const letter = (rect: DOMRect, size: number, vertical: boolean): Box => {
    const [x, y] = [(rect.left + rect.right) / 2, (rect.top + rect.bottom) / 2];
    return vertical ? { left: x - size / 2, right: x + size / 2, top: rect.top, bottom: rect.bottom }
      : { left: rect.left, right: rect.right, top: y - size / 2, bottom: y + size / 2 };
  };
  const found: string[] = [];
  let measured = 0;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const parent = node.parentElement;
    if (!parent || !node.textContent?.trim() || parent.closest('[data-level-stars], rp')) continue;
    const style = getComputedStyle(parent);
    const vertical = style.writingMode.startsWith('vertical');
    const reading = parent.closest('rt');
    const column = vertical && reading ? reading.getBoundingClientRect() : null;
    for (let at = 0; at < node.textContent.length; at++) {
      const range = document.createRange();
      range.setStart(node, at); range.setEnd(node, at + 1);
      const box = column ? { left: column.left - 1, right: column.right + 1, top: column.top, bottom: column.bottom }
        : letter(range.getBoundingClientRect(), parseFloat(style.fontSize), vertical);
      measured += 1;
      if (stars.some(star => meets(star.box, box))) found.push(`${reading ? 'reading' : 'letter'} ${node.textContent[at]}`);
    }
  }
  stars.forEach((star, index) => stars.slice(index + 1).forEach(other => {
    if (star.row !== other.row && meets(star.box, other.box)) found.push('stars of another word');
  }));
  return { stars: stars.length, measured, found };
});
