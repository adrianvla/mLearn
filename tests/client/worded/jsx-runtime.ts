import * as base from 'react/jsx-runtime';
import { isPhrase, worded } from '@mlearn/texts';

/** Draws the stand-ins of these tests. They print what a feature hands them on plain elements, so what reaches one is
 * worded here, in English, as the shared components do. */
const say = (value: unknown): unknown => isPhrase(value) ? worded('en', value).text : Array.isArray(value) ? value.map(say) : value;
/** An attribute is one text, also where a stand-in puts it together. */
const whole = (name: string, value: unknown) => name !== 'children' && Array.isArray(value) ? value.join('') : value;
const saying = (type: unknown, props: Record<string, unknown>) => typeof type === 'string'
  ? Object.fromEntries(Object.entries(props).map(([name, value]) => [name, whole(name, say(value))])) : props;

export const Fragment = base.Fragment;
export const jsx = (type: Parameters<typeof base.jsx>[0], props: Record<string, unknown>, key?: string) => base.jsx(type, saying(type, props), key);
export const jsxs = (type: Parameters<typeof base.jsxs>[0], props: Record<string, unknown>, key?: string) => base.jsxs(type, saying(type, props), key);
