import { isFailure, RuntimeError } from '@mlearn/runtime-client';

/** What the desktop and the modules of the phones refuse, with what the runtime said about it. A phone can only hand on text. */
export function nativeControlFailure(error: unknown): never {
  if (error instanceof RuntimeError || typeof error !== 'object' || error === null) throw error;
  const told = 'code' in error && error.code === 'failure' && 'message' in error && typeof error.message === 'string' ? read(error.message) : error;
  if ('failure' in told && isFailure(told.failure)) throw new RuntimeError(told.failure);
  throw error;
}
function read(text: string): object {
  try { const value: unknown = JSON.parse(text); return typeof value === 'object' && value !== null ? value : {}; }
  catch { return {}; }
}
