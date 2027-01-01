import { isFailure, RuntimeError } from '@mlearn/runtime-client';

/** Expo coded exceptions and the desktop's error answers keep what the runtime said about them. */
export function nativeControlFailure(error: unknown): never {
  if (error instanceof RuntimeError) throw error;
  if (typeof error === 'object' && error !== null
    && 'code' in error && typeof error.code === 'string' && error.code.length > 0 && error.code.length <= 128) {
    if ('failure' in error && isFailure(error.failure)) throw new RuntimeError(error.code, error.failure.kind, error.failure);
    if ('message' in error && typeof error.message === 'string' && error.message.length <= 2048) throw new RuntimeError(error.code, error.message);
  }
  throw error;
}
