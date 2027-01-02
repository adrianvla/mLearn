import { createContext, type Context } from 'react';

/** Every context of a page. `PagePortal` says them again in what the page opens over itself. */
export const pageContexts = new Set<Context<unknown>>();

/** What a page says about everything in it. It also holds in what the page opens over itself: a dialog, a panel, a
 * menu, a hint. A context made with React's own function does not get there on a phone, so that one is right only for
 * what belongs to the layout of the page, such as the height of a row. */
export function createPageContext<Value>(start: Value): Context<Value> {
  const context = createContext(start);
  pageContexts.add(context as Context<unknown>);
  return context;
}
