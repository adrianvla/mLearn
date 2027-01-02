import { createElement, use, type ComponentType, type PropsWithChildren, type ReactNode } from 'react';
import { Platform } from 'react-native';
import { Portal as DrawnElsewhere } from '@rn-primitives/portal';
import { pageContexts } from './pageContext';

/** The only way to open something over the page. Phones draw it beside the page, and hints are drawn so everywhere:
 * what the page said is said again there. Radix draws the others in a browser with a portal of React, which keeps
 * every context, and it clones its direct child, so nothing may stand in between. */
export function PagePortal<Props extends PropsWithChildren>({ of: Portal, children, ...rest }: Props & { readonly of: ComponentType<Props> }) {
  const page = [...pageContexts].map(context => [context, use(context)] as const);
  const isKept = Platform.OS === 'web' && (Portal as unknown) !== DrawnElsewhere;
  return createElement(Portal, rest as unknown as Props, isKept ? children
    : page.reduce<ReactNode>((inside, [Said, value]) => <Said.Provider value={value}>{inside}</Said.Provider>, children));
}
