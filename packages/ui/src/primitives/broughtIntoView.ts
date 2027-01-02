import { createContext, useContext, useEffect, type RefObject } from 'react';
import { AccessibilityInfo, Platform, type ScrollView, type Text, type View } from 'react-native';

/** What scrolls the page a part stands on, where it is seen and what moves in it. A browser finds that out by itself. */
type Page = { readonly scroll: RefObject<ScrollView | null>; readonly frame: RefObject<View | null>; readonly content: RefObject<View | null> };
export const PageScroll = createContext<Page | null>(null);

/**
 * Brings what has just appeared into view and gives it the focus, if nobody could see it: a press further down would
 * otherwise seem to do nothing. Where it can be seen the focus stays with what was pressed, and the page stays where it is.
 */
export function useBroughtIntoView(target: RefObject<Text | null>) {
  const page = useContext(PageScroll);
  useEffect(() => {
    const node = target.current;
    if (!node) return;
    if (Platform.OS !== 'web') {
      const content = page?.content.current;
      if (!page || !content) return;
      node.measureLayout(content, (_x, y) => page.frame.current?.measureInWindow((_left, top) => node.measureInWindow((_nodeLeft, nodeTop, _width, height) => {
        if (nodeTop + height > top) return;
        page.scroll.current?.scrollTo({ y, animated: false });
        AccessibilityInfo.sendAccessibilityEvent(node, 'focus');
      })));
      return;
    }
    if (!(node instanceof HTMLElement)) return;
    const seen = new IntersectionObserver(([entry]) => {
      seen.disconnect();
      // A screen that is kept behind another one has no size.
      if (!entry || entry.isIntersecting || entry.boundingClientRect.height === 0) return;
      const held = document.activeElement;
      const isTyping = held instanceof HTMLInputElement || held instanceof HTMLTextAreaElement;
      // Below what can be seen it only matters to somebody who has just pressed something: a page that opens stays at its top.
      const isBelow = entry.boundingClientRect.top > window.innerHeight / 2;
      if (isTyping || isBelow && (!held || held === document.body)) return;
      node.focus();
    });
    seen.observe(node);
    return () => seen.disconnect();
  }, []);
}
