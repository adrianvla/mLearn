import { createContext, useContext } from 'react';

/** The height a row gives to everything that can be pressed or read in it, so that a badge and a button side by side are
 * as tall. It is the height alone: type and width stay the control's own, and so does the height outside such a row. */
export const RowHeight = createContext<'regular' | 'compact' | null>(null);
export const useRowHeight = () => useContext(RowHeight);
