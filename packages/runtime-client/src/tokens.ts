import type { AnalyzedToken, Candidate, TokenContent } from '@mlearn/contracts';

/** Whether it is a word, also one that the dictionary does not have. A comma is none. */
export const isWord = (token: AnalyzedToken | null | undefined): token is AnalyzedToken & { content: Exclude<TokenContent, { kind: 'text' }> } => !!token && token.content.kind !== 'text';

const none: Candidate[] = [];
/** The items a token can be, the likeliest first. Only a word with an entry has any. */
export const candidatesOf = (token: AnalyzedToken | null | undefined): Candidate[] =>
  token?.content.kind === 'word' ? token.content.candidates : none;
