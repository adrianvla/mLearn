import type { Locator } from '@playwright/test';

/** The closing marks that begin a line of a text laid out left to right, each with the letters before it. */
export const marksAtLineStart = (text: Locator) => text.evaluate(root => {
  const found: string[] = [];
  let lines = 1;
  let read = '';
  let previous: number | null = null;
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode(); node; node = walker.nextNode()) {
    const content = node.textContent ?? '';
    if (node.parentElement?.closest('rt, rp, [data-level-stars]')) continue;
    for (let at = 0; at < content.length; at++) {
      const range = document.createRange();
      range.setStart(node, at); range.setEnd(node, at + 1);
      const rect = range.getBoundingClientRect();
      if (!rect.width) continue;
      const middle = (rect.top + rect.bottom) / 2;
      // Another line stands at least a letter lower; a word with a reading sits only a little off its neighbours.
      if (previous !== null && middle > previous + rect.width) {
        lines += 1;
        if (/[、。，．！？」』）】〉》〕｝”’,.!?)\]}]/.test(content[at])) found.push(`${read.slice(-4)} | ${content[at]}`);
      }
      previous = middle;
      read += content[at];
    }
  }
  return { lines, found };
});
