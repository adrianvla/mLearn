import { createContext } from 'react';

/** What the controls inside a surface are drawn on. A notice or a menu over dark media sets it, so every button in it
 * takes the media material in both themes; a button's own `surface` still wins. */
export const ControlGround = createContext<'content' | 'media'>('content');
