import type { AnalyzedToken, Candidate } from '@mlearn/contracts';

const none: Candidate[] = [];
/** The items a token can be, the likeliest first. Only a word with an entry has any. */
export const candidatesOf = (token: AnalyzedToken | null | undefined): Candidate[] =>
  token?.content.kind === 'word' ? token.content.candidates : none;
