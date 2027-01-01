import type { Failure } from '@mlearn/contracts';

/** What the client finds out by itself, before or after the runtime was asked. */
type Own = 'busy' | 'cancelled' | 'declined' | 'not_ready' | 'bug';
/** A call that did not work. `failure` says why. What only the client noticed has no number, because the log has no line for it;
 * the message is for whoever reads the console. */
export class RuntimeError extends Error {
  readonly failure: Failure | { readonly kind: 'declined' | 'bug'; readonly number: null };
  constructor(why: Failure | Own, message = '') {
    super(message || (typeof why === 'string' ? why : why.kind));
    this.name = 'RuntimeError';
    this.failure = typeof why !== 'string' ? why : why === 'declined' || why === 'bug' ? { kind: why, number: null } : { kind: why };
  }
}
export type Why = RuntimeError['failure'];

const kinds = Object.keys({
  busy: true, cancelled: true, changed: true, missing: true, source_missing: true, not_ready: true, needs_setup: true,
  unreachable: true, too_much: true, too_large: true, too_many: true, no_space: true, no_permission: true, other_language: true, refused: true, declined: true, bug: true,
} satisfies Record<Failure['kind'], true>);
/** Whether it is a kind that this interface knows. Its values come from the same build as the kind. */
export const isFailure = (value: unknown): value is Failure =>
  typeof value === 'object' && value !== null && 'kind' in value && kinds.includes(value.kind as string);

/** Why it did not work, if a call was what failed. */
export const failureOf = (cause: unknown): Why | null => cause instanceof RuntimeError ? cause.failure : null;
/** Whether it is this kind of failure. */
export const failedAs = (cause: unknown, ...of: readonly Failure['kind'][]): boolean => {
  const why = failureOf(cause);
  return why !== null && of.includes(why.kind);
};
