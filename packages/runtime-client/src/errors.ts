import type { Failure } from '@mlearn/contracts';

/** A call that did not work. `failure` says why, as the runtime told it; without one the answer never came or made no sense. */
export class RuntimeError extends Error {
  constructor(readonly code: string, message: string, readonly failure: Failure | null = null) { super(message); this.name = 'RuntimeError'; }
}

const kinds = Object.keys({
  busy: true, cancelled: true, changed: true, missing: true, source_missing: true, not_ready: true, needs_setup: true,
  unreachable: true, too_much: true, too_large: true, too_many: true, no_space: true, no_permission: true, refused: true, bug: true,
} satisfies Record<Failure['kind'], true>);
/** Whether it is a kind that this interface knows. Its values come from the same build as the kind. */
export const isFailure = (value: unknown): value is Failure =>
  typeof value === 'object' && value !== null && 'kind' in value && kinds.includes(value.kind as string);

/** Why it did not work, if the runtime said so. */
export const failureOf = (cause: unknown): Failure | null => cause instanceof RuntimeError ? cause.failure : null;
