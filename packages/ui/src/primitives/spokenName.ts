import { text, type Said } from '@mlearn/texts';
import type { Reader } from '@mlearn/texts/react';

/** The long language puts a text in brackets and fills it up. */
const bare = (words: string) => words.replace(/[⟦⟧~]/g, '').toLowerCase();

/**
 * What a control is called by a voice. What can be seen on it is part of that, so that somebody can say what she reads. Of a
 * name that is missing in the language of what is seen, only the values stay: "Enregistrer: bridge" and never "Save bridge".
 */
export function spokenName(read: Reader, seen: Said, name: Said): string {
  const visible = read(seen), spoken = read(name);
  if (!visible || bare(spoken).includes(bare(visible))) return spoken;
  const isEnglish = (said: Said) => read.drawn(said).parts.some(part => part.english);
  const { parts } = read.drawn(name);
  const rest = isEnglish(name) && !isEnglish(seen) ? parts.filter(part => part.given || part.writing).map(part => part.text).join(', ') : spoken;
  return rest ? read(text('control.valued', { name: visible, value: rest })) : visible;
}
